//! Strict, test-only process double. It cannot contact Azure or execute a command.
use serde_json::Value;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let result = run();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let script = env::var("TUX_FAKE_SCRIPT")?;
    let position = env::var("TUX_FAKE_POSITION")?;
    let calls: Vec<Value> = serde_json::from_slice(&fs::read(script)?)?;
    let index: usize = fs::read_to_string(&position)?.parse()?;
    let actual: Vec<String> = env::args().skip(1).collect();
    let call = calls
        .get(index)
        .ok_or_else(|| format!("Unexpected Azure call: {actual:?}"))?;
    let expected: Vec<String> = serde_json::from_value(call["args"].clone())?;
    if !actual.starts_with(&expected) {
        return Err(format!("Call {index}: expected {expected:?}; got {actual:?}").into());
    }
    if call["inspectBuild"] == true {
        let file = &actual[actual
            .iter()
            .position(|a| a == "--file")
            .ok_or("Missing Dockerfile")?
            + 1];
        let context = &actual[actual
            .iter()
            .position(|a| a == "--no-wait")
            .ok_or("Missing no-wait")?
            + 1];
        if !std::path::Path::new(file).is_absolute()
            || !std::path::Path::new(file).is_file()
            || !std::path::Path::new(context)
                .join("admin/src/Tuxlet.Admin/Tuxlet.Admin.csproj")
                .is_file()
            || std::path::Path::new(context)
                .join("config.example.json")
                .exists()
        {
            return Err("Invalid or unfiltered ACR build context".into());
        }
    }
    fs::write(position, (index + 1).to_string())?;
    if let Some(error) = call["error"].as_str() {
        return Err(error.into());
    }
    println!("{}", call["response"]);
    Ok(())
}
