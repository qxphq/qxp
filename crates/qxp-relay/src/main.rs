use qxp_protocol::types::ProvisioningRecord;
use qxp_protocol::{b64, cbor, origin};
use qxp_relay::{DEFAULT_LIMITS, Relay, router, system_clock};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage:
  qxp-relay serve --db PATH --listen ADDR
      Serve plain HTTP on ADDR (e.g. 127.0.0.1:8080). Put a TLS proxy in front:
      clients only accept https:// origins.
  qxp-relay provision --db PATH --origin ORIGIN
      Create a one-time provisioning invite and print the provisioning record
      as unpadded base64url of its CBOR.";

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().ok_or(USAGE)?;
    let opt = |name: &str| -> Result<&str, String> {
        let i = args.iter().position(|a| a == name).ok_or(format!("missing {name}\n{USAGE}"))?;
        args.get(i + 1).map(String::as_str).ok_or(format!("missing value for {name}"))
    };
    let open = || -> Result<Relay, String> {
        let conn = rusqlite::Connection::open(opt("--db")?).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
        Relay::open(conn, DEFAULT_LIMITS, system_clock()).map_err(|e| e.to_string())
    };
    match cmd.as_str() {
        "provision" => {
            let origin = opt("--origin")?;
            if !origin::is_valid_origin(origin) {
                return Err(format!("invalid relay origin: {origin}"));
            }
            let mut cap = [0u8; 32];
            std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut cap)).map_err(|e| e.to_string())?;
            open()?.add_invite(&cap).map_err(|e| format!("{e:?}"))?;
            println!("{}", b64::encode(&cbor::to_vec(&ProvisioningRecord::new(origin.into(), cap))));
            Ok(())
        }
        "serve" => {
            let listen = opt("--listen")?.to_owned();
            let relay = Arc::new(open()?);
            tokio::runtime::Runtime::new().map_err(|e| e.to_string())?.block_on(async move {
                let purger = relay.clone();
                tokio::spawn(async move {
                    let mut tick = tokio::time::interval(Duration::from_secs(60));
                    loop {
                        tick.tick().await;
                        if let Err(e) = purger.purge_expired() {
                            eprintln!("purge failed: {e:?}");
                        }
                    }
                });
                let listener = tokio::net::TcpListener::bind(&listen).await.map_err(|e| e.to_string())?;
                eprintln!("qxp-relay listening on {listen}");
                axum::serve(listener, router(relay))
                    .with_graceful_shutdown(async { tokio::signal::ctrl_c().await.ok(); })
                    .await
                    .map_err(|e| e.to_string())
            })
        }
        _ => Err(USAGE.into()),
    }
}
