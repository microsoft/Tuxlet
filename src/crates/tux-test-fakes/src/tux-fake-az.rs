//! Strict, test-only `az` double. It cannot contact Azure or start processes.
//!
//! `TUX_FAKE_AZ_SCRIPT` names a JSON array of expected calls:
//! `{"args": [..], "response": <json>}` or
//! `{"args": [..], "error": "message", "exitCode": n}`.
//! `TUX_FAKE_AZ_STATE` names a file holding the index of the next call.
use serde_json::Value;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("tux-fake-az: {error}");
            ExitCode::from(97)
        }
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let script = env::var("TUX_FAKE_AZ_SCRIPT").map_err(|_| "TUX_FAKE_AZ_SCRIPT is not set")?;
    let state = env::var("TUX_FAKE_AZ_STATE").map_err(|_| "TUX_FAKE_AZ_STATE is not set")?;
    let calls: Vec<Value> = serde_json::from_slice(&fs::read(script)?)?;
    let index: usize = fs::read_to_string(&state)?.trim().parse()?;
    let actual: Vec<String> = env::args().skip(1).collect();

    let call = calls
        .get(index)
        .ok_or_else(|| format!("unexpected az call {index}: {actual:?}"))?;
    let expected: Vec<String> = serde_json::from_value(call["args"].clone())?;
    if actual != expected {
        return Err(format!("call {index}: expected {expected:?}; got {actual:?}").into());
    }
    fs::write(&state, (index + 1).to_string())?;

    if let Some(error) = call["error"].as_str() {
        eprintln!("{error}");
        let code = call["exitCode"].as_u64().unwrap_or(1);
        return Ok(ExitCode::from(u8::try_from(code)?));
    }
    println!("{}", call["response"]);
    Ok(ExitCode::SUCCESS)
}
