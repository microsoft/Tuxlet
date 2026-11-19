use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    azure::{Azure, Runtime, path_text},
    shell_quote,
    store::{Store, atomic_write, private_dir},
    string,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub resource_id: String,
    pub kind: String,
    pub ssh_host: String,
    pub config_file: PathBuf,
    pub local_port: u16,
    pub forwarded_port: Option<u16>,
    pub control_port: u16,
    pub token: String,
    pub status: String,
    pub error: Option<String>,
    pub subscription: String,
    pub group: String,
    pub bastion: String,
    pub bus_id: Option<String>,
    /// What the worker is doing while the session is starting, relayed as caller progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
}

impl Session {
    pub fn public(&self) -> Value {
        json!({"id":self.id,"resourceId":self.resource_id,"kind":self.kind,"sshHost":self.ssh_host,
            "environment":self.resource_id.rsplit('/').next(),
            "sshConfigFile":self.config_file,"localPort":self.local_port,"forwardedPort":self.forwarded_port,
            "address":self.forwarded_port.map(|port| format!("127.0.0.1:{port}")),
            "status":self.status,"error":self.error,"nextAction":"connect"})
    }
}

pub fn records(store: &Store) -> Result<Vec<Session>> {
    let directory = store.root.join("sessions");
    match fs::read_dir(directory) {
        Ok(entries) => entries
            .filter_map(|entry| match entry {
                Ok(entry) if entry.path().extension().is_some_and(|e| e == "json") => {
                    Some(Ok(entry))
                }
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            })
            .map(|entry| Ok(serde_json::from_slice(&fs::read(entry?.path())?)?))
            .collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

pub fn control(session: &Session, action: &str) -> Result<Value> {
    if action != "status" && action != "close" {
        bail!("Unsupported connection control action.");
    }
    let mut stream = TcpStream::connect_timeout(
        &([127, 0, 0, 1], session.control_port).into(),
        Duration::from_secs(2),
    )?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    writeln!(stream, "{}", json!({"token":session.token,"action":action}))?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut body = Vec::new();
    stream.take(4096).read_to_end(&mut body)?;
    let response: Value = serde_json::from_slice(&body)?;
    if response["id"] != session.id {
        bail!("Connection worker identity mismatch; no process was terminated.");
    }
    Ok(response)
}

pub fn inspect(session: &Session) -> Value {
    let mut value = session.public();
    if session.status == "ready" {
        match control(session, "status") {
            Ok(current) => value["status"] = current["status"].clone(),
            Err(error) => {
                value["status"] = json!("unreachable");
                value["error"] = json!(format!(
                    "Worker unavailable: {error:#}. No PID-only cleanup is attempted."
                ));
            }
        }
    }
    value
}

pub fn close(store: &Store, session: &Session) -> Result<()> {
    if session.status == "closed" {
        return Ok(());
    }
    control(session, "close")
        .context("Could not reach owned worker; no process was killed using an unverified PID")?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let current: Session = store
            .read(&format!("sessions/{}.json", session.id))?
            .context("Connection record disappeared during cleanup")?;
        match current.status.as_str() {
            "closed" => return Ok(()),
            "failed" => bail!(
                "Connection cleanup was not confirmed: {}",
                current.error.as_deref().unwrap_or("inspect worker log")
            ),
            _ => {}
        }
        if Instant::now() >= deadline {
            bail!(
                "Connection cleanup is still pending; inspect connections show and the worker log."
            );
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn key_path(root: &Path, resource: &str) -> PathBuf {
    root.join("keys").join(
        Uuid::new_v5(
            &Uuid::NAMESPACE_URL,
            resource.to_ascii_lowercase().as_bytes(),
        )
        .to_string(),
    )
}

pub fn public_key(root: &Path, resource: &str) -> Result<String> {
    let key = key_path(root, resource);
    private_dir(key.parent().unwrap())?;
    // Concurrent creates/connects for one VM must not race ssh-keygen over the same files.
    let _generating = Store::new(root.to_path_buf())
        .lock_resource(
            &format!("key:{}", resource.to_ascii_lowercase()),
            Duration::from_secs(60),
        )?
        .context("Another Tuxlet command is still generating this VM's SSH key; retry.")?;
    if !key.exists() {
        let status = Command::new("ssh-keygen")
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                "tuxlet-poc",
                "-f",
                path_text(&key)?,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .context("Install OpenSSH (ssh-keygen)")?;
        if !status.success() {
            bail!("ssh-keygen failed; no guest key was enrolled.");
        }
    }
    let public = fs::read_to_string(key.with_extension("pub")).context(
        "Missing public key; preserve the private key and repair its .pub file with ssh-keygen -y.",
    )?;
    validate_public_key(&public)?;
    Ok(public.trim().into())
}

fn validate_public_key(key: &str) -> Result<()> {
    use base64::Engine;
    let parts: Vec<_> = key.split_whitespace().collect();
    if parts.len() < 2 || parts[0] != "ssh-ed25519" {
        bail!("Expected an OpenSSH ed25519 public key.");
    }
    base64::engine::general_purpose::STANDARD
        .decode(parts[1])
        .context("Invalid public key encoding")?;
    Ok(())
}

fn port() -> Result<u16> {
    Ok(TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

fn ssh(session: &Session) -> Command {
    let mut command = Command::new("ssh");
    command.args([
        "-F",
        session.config_file.to_str().unwrap(),
        "-o",
        "ConnectTimeout=15",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
    ]);
    command
}

pub fn ssh_run(session: &Session, command: &[String], interactive: bool) -> Result<()> {
    let mut child = ssh(session);
    if interactive {
        child.arg("-t");
    } else {
        child.args(["-o", "BatchMode=yes"]);
    }
    child.arg(&session.ssh_host);
    if !command.is_empty() {
        child.arg(
            command
                .iter()
                .map(|s| shell_quote(s))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    let status = child.status().context("Start OpenSSH")?;
    if !status.success() {
        bail!("SSH exited with {status}.");
    }
    Ok(())
}

pub fn ssh_script(session: &Session, script: &str) -> Result<()> {
    let mut child = ssh(session)
        .args(["-o", "BatchMode=yes", &session.ssh_host, "bash -se"])
        .stdout(Stdio::from(std::io::stderr()))
        .stdin(Stdio::piped())
        .stdout(Stdio::from(std::io::stderr()))
        .spawn()?;
    child
        .stdin
        .take()
        .context("SSH stdin unavailable")?
        .write_all(script.replace("\r\n", "\n").as_bytes())?;
    if !child.wait()?.success() {
        bail!("Guest setup failed. Inspect the SSH output; no success was recorded.");
    }
    Ok(())
}

impl<A: Azure> Runtime<A> {
    pub fn prepare(
        &self,
        vm: &Value,
        kind: &str,
        bus_id: Option<&str>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Session> {
        progress("Checking VM ownership and power state");
        self.owner(vm)?;
        let environment = self.environment(vm)?;
        if environment["powerState"] != "running" {
            bail!(
                "The VM must be running. Use `tux start` first; preparation never silently starts compute."
            );
        }
        if let Some(bus) = bus_id {
            validate_bus_id(bus)?;
        }
        let id = string(vm, "id")?;
        for session in records(&self.store)? {
            if session.resource_id.eq_ignore_ascii_case(id)
                && session.kind == kind
                && session.bus_id.as_deref() == bus_id
                && control(&session, "status").is_ok_and(|v| v["status"] == "ready")
            {
                progress(&format!("Reusing open connection {}", session.id));
                return Ok(session);
            }
        }
        let key = key_path(&self.store.root, id);
        if !key.exists() {
            progress("Generating a local SSH key for this VM");
        }
        let public = public_key(&self.store.root, id)?;
        let user = &self.config.ssh_user;
        progress(
            "Enrolling the SSH key and reading the host key through Azure Run Command (often 30-90s)",
        );
        // ARM Run Command is the authenticated enrollment channel. Never trust ssh-keyscan alone.
        let enrollment = format!(
            "set -eu\ninstall -d -m 700 -o {user} -g {user} /home/{user}/.ssh\ntouch /home/{user}/.ssh/authorized_keys\ngrep -qxF {} /home/{user}/.ssh/authorized_keys || printf '%s\\n' {} >> /home/{user}/.ssh/authorized_keys\nchown {user}:{user} /home/{user}/.ssh/authorized_keys\nchmod 600 /home/{user}/.ssh/authorized_keys\nprintf 'TUX_HOST_KEY='\ncat /etc/ssh/ssh_host_ed25519_key.pub\nprintf '\\nTUX_COMMAND_OK\\n'\n",
            shell_quote(&public),
            shell_quote(&public)
        );
        let result = self.run_script(id, &enrollment)?;
        let host_key = result
            .lines()
            .find_map(|line| line.strip_prefix("TUX_HOST_KEY="))
            .context("Guest did not return its SSH host key")?;
        validate_public_key(host_key)?;
        let alias = format!(
            "tuxlet-{}",
            Uuid::new_v5(&Uuid::NAMESPACE_URL, id.to_ascii_lowercase().as_bytes()).simple()
        );
        let session_id = Uuid::new_v4().to_string();
        let config_file = self
            .store
            .root
            .join("ssh")
            .join(format!("{session_id}.conf"));
        let known_hosts = self
            .store
            .root
            .join("ssh")
            .join(format!("{session_id}.known_hosts"));
        atomic_write(
            &known_hosts,
            format!("{alias} {}\n", host_key.trim()).as_bytes(),
        )?;
        let local_port = port()?;
        let quoted_path = |path: &Path| -> Result<String> {
            let text = path_text(path)?;
            if text.contains(['"', '\r', '\n']) {
                bail!("Unsupported SSH path characters.");
            }
            Ok(format!("\"{}\"", text.replace('\\', "/")))
        };
        let config = format!(
            "Host {alias}\n  HostName 127.0.0.1\n  Port {local_port}\n  User {user}\n  IdentityFile {}\n  IdentitiesOnly yes\n  HostKeyAlias {alias}\n  UserKnownHostsFile {}\n  StrictHostKeyChecking yes\n",
            quoted_path(&key)?,
            quoted_path(&known_hosts)?
        );
        atomic_write(&config_file, config.as_bytes())?;
        let forwarded_port = if kind == "rdp" {
            let mut selected = port()?;
            while selected == local_port {
                selected = port()?;
            }
            Some(selected)
        } else {
            None
        };
        let session = Session {
            id: session_id.clone(),
            resource_id: id.into(),
            kind: kind.into(),
            ssh_host: alias,
            config_file,
            local_port,
            forwarded_port,
            control_port: 0,
            token: Uuid::new_v4().to_string(),
            status: "starting".into(),
            error: None,
            subscription: self.config.subscription_id.clone(),
            group: self.config.shared_resource_group.clone(),
            bastion: self.config.bastion.clone(),
            bus_id: bus_id.map(str::to_owned),
            stage: None,
        };
        progress("Starting the connection worker");
        let record = self.store.root.join(format!("sessions/{session_id}.json"));
        self.store
            .write(&format!("sessions/{session_id}.json"), &session)?;
        let log = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(record.with_extension("log"))?;
        let mut worker = Command::new(std::env::current_exe()?);
        worker
            .args(["__session-worker", path_text(&record)?])
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // A worker without a console (DETACHED_PROCESS) makes Windows open a visible
            // console window for each console child it starts (az, ssh). CREATE_NO_WINDOW
            // gives the worker its own hidden console, which those children inherit, while
            // keeping it independent of this terminal.
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            worker.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
            keep_stdio_from_worker();
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            worker.process_group(0);
        }
        let mut child = worker.spawn()?;
        let deadline = Instant::now() + Duration::from_secs(150);
        let mut reported = None;
        loop {
            let current: Session = serde_json::from_slice(&fs::read(&record)?)?;
            if current.stage.is_some() && current.stage != reported {
                progress(current.stage.as_deref().unwrap_or_default());
                reported = current.stage.clone();
            }
            if current.status == "ready" && control(&current, "status").is_ok() {
                return Ok(current);
            }
            if current.status == "failed" {
                bail!(
                    "Connection failed: {}. See {}.",
                    current.error.unwrap_or_default(),
                    record.with_extension("log").display()
                );
            }
            if child.try_wait()?.is_some() {
                bail!(
                    "Connection worker exited. See {}.",
                    record.with_extension("log").display()
                );
            }
            if Instant::now() >= deadline {
                let _ = control(&current, "close");
                bail!(
                    "Connection preparation timed out; inspect `connections list` and the worker log."
                );
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}

pub fn validate_bus_id(bus: &str) -> Result<()> {
    let Some((hub, port)) = bus.split_once('-') else {
        bail!("USB bus ID must look like 2-1.");
    };
    if hub.is_empty()
        || port.is_empty()
        || !hub.bytes().chain(port.bytes()).all(|b| b.is_ascii_digit())
    {
        bail!("USB bus ID must look like 2-1.");
    }
    Ok(())
}

/// Windows children inherit every inheritable handle, including this CLI's stdio pipes when a
/// caller such as the VS Code extension or a script captures its output. The long-lived worker
/// would then hold those pipes open, so the caller would wait for end-of-file until the tunnel
/// closed. Clearing the inherit flag is enough: `Command` still passes each child explicit
/// inheritable duplicates of the stdio it should receive.
#[cfg(windows)]
#[allow(unsafe_code)]
fn keep_stdio_from_worker() {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetHandleInformation(handle: RawHandle, mask: u32, flags: u32) -> i32;
    }
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        if !handle.is_null() {
            // SAFETY: only clears the inherit flag on this process's own standard handles. Nothing
            // is closed or dereferenced, and an invalid handle just makes the call return FALSE.
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

fn stop_owned(child: &mut Child) -> Result<()> {
    if child.try_wait()?.is_none() {
        #[cfg(windows)]
        {
            let status = Command::new("taskkill.exe")
                .args(["/PID", &child.id().to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if !status.success() && child.try_wait()?.is_none() {
                bail!("Could not stop owned connection process {}", child.id());
            }
        }
        #[cfg(not(windows))]
        {
            child.kill()?;
        }
    }
    child.wait()?;
    Ok(())
}

pub fn worker(path: &Path) -> Result<()> {
    fn stage(path: &Path, session: &mut Session, text: String) -> Result<()> {
        session.stage = Some(text);
        atomic_write(path, &serde_json::to_vec(session)?)
    }
    let mut session: Session = serde_json::from_slice(&fs::read(path)?)?;
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    session.control_port = listener.local_addr()?.port();
    atomic_write(path, &serde_json::to_vec(&session)?)?;
    let mut children = Vec::new();
    let run = (|| -> Result<()> {
        let port = session.local_port;
        stage(
            path,
            &mut session,
            format!("Opening the Azure Bastion tunnel on 127.0.0.1:{port} (often 10-30s)"),
        )?;
        children.push(
            crate::azure::command()
                .args([
                    "network",
                    "bastion",
                    "tunnel",
                    "--name",
                    &session.bastion,
                    "--resource-group",
                    &session.group,
                    "--target-resource-id",
                    &session.resource_id,
                    "--resource-port",
                    "22",
                    "--port",
                    &session.local_port.to_string(),
                    "--subscription",
                    &session.subscription,
                    "--only-show-errors",
                ])
                .stdin(Stdio::null())
                .spawn()?,
        );
        let deadline = Instant::now() + Duration::from_secs(75);
        let mut listening = false;
        loop {
            if children[0].try_wait()?.is_some() {
                bail!("Bastion process exited before becoming ready.");
            }
            if TcpStream::connect_timeout(
                &([127, 0, 0, 1], session.local_port).into(),
                Duration::from_millis(300),
            )
            .is_ok()
            {
                if !listening {
                    listening = true;
                    stage(
                        path,
                        &mut session,
                        "Tunnel is listening; verifying SSH authentication and the pinned host key"
                            .into(),
                    )?;
                }
                let check = ssh(&session)
                    .args(["-o", "BatchMode=yes", &session.ssh_host, "true"])
                    .output()?;
                if check.status.success() {
                    break;
                }
                if Instant::now() >= deadline {
                    bail!(
                        "SSH authentication/readiness failed: {}",
                        String::from_utf8_lossy(&check.stderr)
                    );
                }
            }
            if Instant::now() >= deadline {
                bail!("Bastion listener did not become ready.");
            }
            thread::sleep(Duration::from_millis(500));
        }
        if session.kind == "rdp" {
            let port = session.forwarded_port.context("RDP port missing")?;
            stage(
                path,
                &mut session,
                format!("Checking xrdp and forwarding RDP to 127.0.0.1:{port}"),
            )?;
            let check = ssh(&session)
                .args([
                    "-o",
                    "BatchMode=yes",
                    &session.ssh_host,
                    "systemctl is-active --quiet xrdp && test \"$(passwd -S | cut -d' ' -f2)\" = P",
                ])
                .status()?;
            if !check.success() {
                bail!(
                    "RDP needs `rdp --setup` and a guest password set with `tux ssh VM -- sudo passwd GUEST_USER`."
                );
            }
            children.push(
                ssh(&session)
                    .args([
                        "-N",
                        "-o",
                        "BatchMode=yes",
                        "-o",
                        "ExitOnForwardFailure=yes",
                        "-L",
                        &format!("127.0.0.1:{port}:127.0.0.1:3389"),
                        &session.ssh_host,
                    ])
                    .stdin(Stdio::null())
                    .spawn()?,
            );
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                if children.last_mut().unwrap().try_wait()?.is_some() {
                    bail!("RDP forwarding failed.");
                }
                if TcpStream::connect_timeout(
                    &([127, 0, 0, 1], port).into(),
                    Duration::from_millis(200),
                )
                .is_ok()
                {
                    break;
                }
                if Instant::now() >= deadline {
                    bail!("RDP local listener did not become ready.");
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        let mut usb_stdin = None;
        if session.kind == "yubikey" {
            let bus = session
                .bus_id
                .clone()
                .context("A selected --bus-id is required")?;
            validate_bus_id(&bus)?;
            let attaching = format!("Attaching YubiKey {bus} over USB/IP");
            stage(path, &mut session, attaching)?;
            let mut forwarding = ssh(&session)
                .args([
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ExitOnForwardFailure=yes",
                    "-R",
                    "127.0.0.1:3240:127.0.0.1:3240",
                    &session.ssh_host,
                    "bash -se",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let mut input = forwarding
                .stdin
                .take()
                .context("USB/IP SSH stdin unavailable")?;
            let output = forwarding
                .stdout
                .take()
                .context("USB/IP stdout unavailable")?;
            let (ready_tx, ready_rx) = std::sync::mpsc::channel();
            thread::spawn(move || {
                for line in BufReader::new(output).lines() {
                    match line {
                        Ok(line) => {
                            println!("{line}");
                            if line == "TUX_USB_ATTACHED" {
                                let _ = ready_tx.send(());
                            }
                        }
                        Err(error) => {
                            eprintln!("USB/IP output error: {error}");
                            break;
                        }
                    }
                }
            });
            children.push(forwarding);
            input.write_all(
                include_str!("../../../scripts/yubikey-guest.sh")
                    .replace("\r\n", "\n")
                    .replace("__BUS_ID__", &bus)
                    .as_bytes(),
            )?;
            input.flush()?;
            usb_stdin = Some(input);
            ready_rx
                .recv_timeout(Duration::from_secs(45))
                .context("USB/IP guest did not confirm attachment and FIDO2 access")?;
            if children.last_mut().unwrap().try_wait()?.is_some() {
                bail!("USB/IP forwarding or attachment failed; see the worker log.");
            }
        }
        session.status = "ready".into();
        atomic_write(path, &serde_json::to_vec(&session)?)?;
        loop {
            for child in &mut children {
                if child.try_wait()?.is_some() {
                    bail!("A connection process ended; the session is no longer ready.");
                }
            }
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    let mut body = Vec::new();
                    if let Err(error) = (&mut stream).take(4096).read_to_end(&mut body) {
                        eprintln!("Rejected incomplete local control request: {error}");
                        continue;
                    }
                    if let Ok(request) = serde_json::from_slice::<Value>(&body)
                        && request["token"] == session.token
                        && (request["action"] == "close" || request["action"] == "status")
                    {
                        let close = request["action"] == "close";
                        if let Err(error) = writeln!(
                            stream,
                            "{}",
                            json!({"id":session.id,"status":if close {"closing"} else {"ready"}})
                        ) {
                            eprintln!("Local control response could not be delivered: {error}");
                        }
                        if close {
                            break;
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
            thread::sleep(Duration::from_millis(100));
        }
        drop(usb_stdin);
        if session.kind == "yubikey" {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(status) = children.last_mut().unwrap().try_wait()? {
                    if !status.success() {
                        bail!(
                            "USB/IP guest cleanup failed; inspect the worker log and guest usbip port."
                        );
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    bail!("USB/IP detach was not confirmed before timeout.");
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        Ok(())
    })();
    let mut cleanup_errors = Vec::new();
    for child in children.iter_mut().rev() {
        if let Err(error) = stop_owned(child) {
            cleanup_errors.push(format!("{error:#}"));
        }
    }
    session.status = if run.is_ok() && cleanup_errors.is_empty() {
        "closed"
    } else {
        "failed"
    }
    .into();
    session.error = run.as_ref().err().map(|e| format!("{e:#}"));
    if !cleanup_errors.is_empty() {
        session.error = Some(format!(
            "{}; cleanup: {}",
            session.error.unwrap_or_default(),
            cleanup_errors.join("; ")
        ));
    }
    atomic_write(path, &serde_json::to_vec(&session)?)?;
    run
}

pub fn install_editor_alias(session: &Session) -> Result<()> {
    let home = dirs::home_dir().context("Cannot locate home directory")?;
    let ssh_dir = home.join(".ssh");
    fs::create_dir_all(&ssh_dir)?;
    let global = ssh_dir.join("config");
    let current = match fs::read_to_string(&global) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let include = include_line(session)?;
    if !current.lines().any(|line| line == include) {
        atomic_write(&global, format!("{include}\n{current}").as_bytes())?;
    }
    Ok(())
}

fn include_line(session: &Session) -> Result<String> {
    Ok(format!(
        "Include \"{}\"",
        path_text(&session.config_file)?.replace('\\', "/")
    ))
}

/// Preparation deadlines are minutes; a record still `starting` after this has no live preparer.
const ABANDONED_START: Duration = Duration::from_secs(10 * 60);

/// Remove records whose worker is gone: closed or failed (the worker exited), unreachable (its
/// control port no longer answers, so `close` cannot work), or starting but abandoned. Their log,
/// SSH config, pinned host key, and the exact editor `Include` line tux added are removed too.
/// Per-VM keys stay, and no process is ever stopped.
pub fn prune(store: &Store, dry_run: bool) -> Result<Vec<Value>> {
    let ssh_config = dirs::home_dir().map(|home| home.join(".ssh").join("config"));
    prune_with(store, ssh_config.as_deref(), dry_run)
}

fn prune_with(store: &Store, ssh_config: Option<&Path>, dry_run: bool) -> Result<Vec<Value>> {
    let mut removed = Vec::new();
    let mut includes = Vec::new();
    let mut failures = Vec::new();
    for session in records(store)? {
        // Records name their own files; never follow an id that is not one tux generated.
        if Uuid::parse_str(&session.id).is_err() {
            continue;
        }
        let record = store.root.join(format!("sessions/{}.json", session.id));
        let mut value = inspect(&session);
        let abandoned = session.status == "starting"
            && fs::metadata(&record)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age > ABANDONED_START);
        if abandoned {
            value["status"] = json!("abandoned");
        }
        if !matches!(
            value["status"].as_str(),
            Some("closed" | "failed" | "unreachable" | "abandoned")
        ) {
            continue;
        }
        if !dry_run {
            // The record goes last so a failed removal leaves it listed and retryable.
            let files = [
                store.root.join(format!("sessions/{}.log", session.id)),
                store.root.join(format!("ssh/{}.conf", session.id)),
                store.root.join(format!("ssh/{}.known_hosts", session.id)),
                record,
            ];
            if let Err(error) = files.iter().try_for_each(|file| remove_if_present(file)) {
                failures.push(format!("{}: {error:#}", session.id));
                continue;
            }
            includes.extend(include_line(&session).ok());
        }
        removed.push(value);
    }
    if let Some(path) = ssh_config.filter(|_| !includes.is_empty()) {
        remove_includes(path, &includes)?;
    }
    if !failures.is_empty() {
        bail!(
            "Removed {} connection record(s); could not remove: {}",
            removed.len(),
            failures.join("; ")
        );
    }
    Ok(removed)
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("Could not remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Drop only lines tux wrote verbatim, preserving every other byte of the user's SSH config.
fn remove_includes(path: &Path, includes: &[String]) -> Result<()> {
    let current = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let kept: String = current
        .split_inclusive('\n')
        .filter(|line| {
            !includes
                .iter()
                .any(|include| line.trim_end_matches(['\r', '\n']) == include)
        })
        .collect();
    if kept != current {
        atomic_write(path, kept.as_bytes())?;
    }
    Ok(())
}

fn yubikey_buses(state: &Value, requested: Option<&str>) -> Result<Vec<String>> {
    let devices = state["Devices"]
        .as_array()
        .context("Unsupported usbipd state format")?;
    let devices: Vec<_> = match requested {
        Some(bus) => vec![
            devices
                .iter()
                .find(|device| device["BusId"] == bus)
                .context("Selected USB device not found")?,
        ],
        None => devices.iter().collect(),
    };
    let mut buses = Vec::new();
    for device in devices {
        let instance = device["InstanceId"]
            .as_str()
            .unwrap_or("")
            .to_ascii_uppercase();
        let fido = [
            "0113", "0114", "0115", "0116", "0120", "0402", "0403", "0406", "0407", "0410",
        ]
        .iter()
        .any(|pid| instance.starts_with(&format!("USB\\VID_1050&PID_{pid}")));
        if !fido || device["PersistedGuid"].is_null() || !device["ClientIPAddress"].is_null() {
            continue;
        }
        if let Some(bus) = device["BusId"].as_str() {
            validate_bus_id(bus)?;
            buses.push(bus.to_owned());
        }
    }
    if buses.is_empty() {
        bail!(
            "No supported, shared, unattached YubiKey found. Run `usbipd list` and explicitly share the intended Yubico device with `usbipd bind --busid BUS_ID`."
        );
    }
    Ok(buses)
}

pub fn windows_yubikey_buses(requested: Option<&str>) -> Result<Vec<String>> {
    if !cfg!(windows) {
        bail!("This PoC supports YubiKey forwarding from Windows to Linux only.");
    }
    if let Some(bus) = requested {
        validate_bus_id(bus)?;
    }
    let version = Command::new("usbipd.exe")
        .arg("--version")
        .output()
        .context("Install usbipd-win 5 or later.")?;
    let text = String::from_utf8(version.stdout)?;
    if !version.status.success()
        || text
            .trim()
            .split('.')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .is_none_or(|major| major < 5)
    {
        bail!("usbipd-win 5 or later is required.");
    }
    let output = Command::new("usbipd.exe")
        .arg("state")
        .output()
        .context("Install usbipd-win 5+ and follow the README firewall/sharing prerequisites.")?;
    if !output.status.success() {
        bail!("usbipd state failed.");
    }
    let state: Value = serde_json::from_slice(&output.stdout)?;
    let buses = yubikey_buses(&state, requested)?;
    let status = Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",
        "$ErrorActionPreference='Stop'; $p=@(Get-NetFirewallProfile -PolicyStore ActiveStore); if ($p.Count -eq 0 -or @($p | Where-Object { $_.Enabled -ne 'True' -or $_.DefaultInboundAction -eq 'Allow' }).Count -gt 0) { throw 'Require Windows Firewall inbound blocking' }; if (@(Get-NetFirewallRule -PolicyStore ActiveStore | Where-Object { $_.DisplayName -eq 'usbipd' -and $_.Enabled -eq 'True' -and $_.Direction -eq 'Inbound' -and $_.Action -eq 'Allow' }).Count -gt 0) { throw 'Disable the usbipd inbound LAN allowance before forwarding' }"])
        .status()?;
    if !status.success() {
        bail!("USB/IP firewall prerequisites failed; no forwarding started.");
    }
    Ok(buses)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn yubikey_device(bus: &str) -> Value {
        json!({
            "BusId": bus,
            "InstanceId": "USB\\VID_1050&PID_0407\\test",
            "PersistedGuid": "shared-device",
            "ClientIPAddress": null
        })
    }

    #[test]
    fn yubikey_discovery_filters_unsupported_unshared_and_attached_devices() {
        let mut unsupported = yubikey_device("1-2");
        unsupported["InstanceId"] = json!("USB\\VID_1234&PID_0407\\test");
        let mut unshared = yubikey_device("1-3");
        unshared["PersistedGuid"] = Value::Null;
        let mut attached = yubikey_device("1-4");
        attached["ClientIPAddress"] = json!("127.0.0.1");
        let mut disconnected = yubikey_device("1-5");
        disconnected["BusId"] = Value::Null;
        let state = json!({"Devices": [
            yubikey_device("1-1"), unsupported, unshared, attached, disconnected
        ]});
        assert_eq!(yubikey_buses(&state, None).unwrap(), vec!["1-1"]);
        for bus in ["1-2", "1-3", "1-4", "1-5", "1-6"] {
            assert!(yubikey_buses(&state, Some(bus)).is_err());
        }
    }

    #[test]
    fn yubikey_discovery_preserves_explicit_selection_among_multiple_keys() {
        let state = json!({"Devices": [yubikey_device("1-1"), yubikey_device("2-3")]});
        assert_eq!(yubikey_buses(&state, None).unwrap(), vec!["1-1", "2-3"]);
        assert_eq!(yubikey_buses(&state, Some("2-3")).unwrap(), vec!["2-3"]);
    }

    #[test]
    fn yubikey_discovery_rejects_empty_malformed_or_unsafe_state() {
        assert!(
            yubikey_buses(&json!({"Devices": []}), None)
                .unwrap_err()
                .to_string()
                .contains("usbipd list")
        );
        assert!(yubikey_buses(&json!({}), None).is_err());
        assert!(yubikey_buses(&json!({"Devices": [yubikey_device("1-1; whoami")]}), None).is_err());
    }

    fn test_session(control_port: u16) -> Session {
        Session { id:"local-test".into(),resource_id:"/subscriptions/test/resourceGroups/rg/providers/Microsoft.Compute/virtualMachines/vm".into(),
            kind:"ssh".into(),ssh_host:"test".into(),config_file:PathBuf::new(),local_port:1,forwarded_port:None,control_port,
            token:"private-control-token".into(),status:"ready".into(),error:None,subscription:"test".into(),group:"rg".into(),bastion:"test".into(),bus_id:None,stage:None }
    }

    #[test]
    fn prune_removes_only_records_whose_worker_is_gone() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("state"));
        let ssh_config = temp.path().join("ssh_config");
        let live = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut sessions = Vec::new();
        for (status, port) in [
            ("closed", 1),
            ("failed", 1),
            ("ready", dead_port),
            ("ready", live.local_addr().unwrap().port()),
            ("starting", 0),
        ] {
            let mut session = test_session(port);
            session.id = Uuid::new_v4().to_string();
            session.status = status.into();
            session.config_file = store.root.join(format!("ssh/{}.conf", session.id));
            for file in [
                format!("sessions/{}.log", session.id),
                format!("ssh/{}.conf", session.id),
                format!("ssh/{}.known_hosts", session.id),
            ] {
                atomic_write(&store.root.join(file), b"x").unwrap();
            }
            store
                .write(&format!("sessions/{}.json", session.id), &session)
                .unwrap();
            sessions.push(session);
        }
        let key = key_path(&store.root, &sessions[0].resource_id);
        atomic_write(&key, b"private").unwrap();
        let includes: String = sessions
            .iter()
            .map(|s| format!("{}\r\n", include_line(s).unwrap()))
            .collect();
        fs::write(&ssh_config, format!("Host mine\r\n{includes}  User me\n")).unwrap();
        // The live worker answers every status probe, so its record must survive.
        let ready_id = sessions[3].id.clone();
        thread::spawn(move || {
            for stream in live.incoming() {
                let mut stream = stream.unwrap();
                let mut input = String::new();
                stream.read_to_string(&mut input).unwrap();
                writeln!(stream, "{}", json!({"id":ready_id,"status":"ready"})).unwrap();
            }
        });

        let preview = prune_with(&store, Some(&ssh_config), true).unwrap();
        assert_eq!(preview.len(), 3);
        assert_eq!(records(&store).unwrap().len(), 5);

        let removed = prune_with(&store, Some(&ssh_config), false).unwrap();
        let statuses: Vec<_> = removed.iter().map(|v| v["status"].clone()).collect();
        assert_eq!(statuses.len(), 3);
        for status in ["closed", "failed", "unreachable"] {
            assert!(statuses.contains(&json!(status)), "{status} not pruned");
        }
        let kept: Vec<_> = records(&store).unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(kept.len(), 2);
        assert!(kept.contains(&sessions[3].id) && kept.contains(&sessions[4].id));
        for session in &sessions[..3] {
            assert!(
                !store
                    .root
                    .join(format!("sessions/{}.log", session.id))
                    .exists()
            );
            assert!(!store.root.join(format!("ssh/{}.conf", session.id)).exists());
            assert!(
                !store
                    .root
                    .join(format!("ssh/{}.known_hosts", session.id))
                    .exists()
            );
        }
        assert!(
            store
                .root
                .join(format!("ssh/{}.conf", sessions[3].id))
                .exists()
        );
        assert!(key.exists(), "per-VM keys must survive pruning");
        let remaining = fs::read_to_string(&ssh_config).unwrap();
        let expected = format!(
            "Host mine\r\n{}\r\n{}\r\n  User me\n",
            include_line(&sessions[3]).unwrap(),
            include_line(&sessions[4]).unwrap()
        );
        assert_eq!(remaining, expected);
    }

    #[test]
    fn close_waits_for_confirmed_cleanup_and_public_output_hides_control_token() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("state");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let session = test_session(listener.local_addr().unwrap().port());
        assert!(session.public().get("token").is_none());
        Store::new(root.clone())
            .write("sessions/local-test.json", &session)
            .unwrap();
        let (ack_tx, ack_rx) = std::sync::mpsc::channel();
        let (finish_tx, finish_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let worker_root = root.clone();
        let worker_session = session.clone();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = String::new();
            stream.read_to_string(&mut input).unwrap();
            let request: Value = serde_json::from_str(&input).unwrap();
            assert_eq!(request["token"], worker_session.token);
            assert_eq!(request["action"], "close");
            writeln!(
                stream,
                "{}",
                json!({"id":worker_session.id,"status":"closing"})
            )
            .unwrap();
            drop(stream);
            ack_tx.send(()).unwrap();
            finish_rx.recv().unwrap();
            let mut closed = worker_session;
            closed.status = "closed".into();
            Store::new(worker_root)
                .write("sessions/local-test.json", &closed)
                .unwrap();
        });
        let client = thread::spawn(move || {
            result_tx.send(close(&Store::new(root), &session)).unwrap();
        });
        ack_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(result_rx.recv_timeout(Duration::from_millis(30)).is_err());
        finish_tx.send(()).unwrap();
        result_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
        worker.join().unwrap();
        client.join().unwrap();
    }

    #[test]
    fn control_rejects_another_workers_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let session = test_session(listener.local_addr().unwrap().port());
        assert!(control(&session, "arbitrary").is_err());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = Vec::new();
            stream.read_to_end(&mut input).unwrap();
            writeln!(
                stream,
                "{}",
                json!({"id":"not-this-session","status":"ready"})
            )
            .unwrap();
        });
        assert!(
            control(&session, "status")
                .unwrap_err()
                .to_string()
                .contains("identity mismatch")
        );
        server.join().unwrap();
    }
    #[test]
    fn shell_and_hardware_selectors_cannot_inject_commands() {
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
        assert!(validate_bus_id("11-1").is_ok());
        assert!(validate_bus_id("11-1; touch /tmp/no").is_err());
        assert!(validate_bus_id("-1").is_err());
    }
    #[test]
    fn resource_identity_is_stable_across_case_and_not_path_traversal() {
        assert_eq!(
            key_path(Path::new("root"), "/SUBS/VM"),
            key_path(Path::new("root"), "/subs/vm")
        );
        assert_eq!(
            key_path(Path::new("root"), "../../other").parent().unwrap(),
            Path::new("root").join("keys")
        );
    }
}
