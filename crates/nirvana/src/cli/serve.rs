use std::io::ErrorKind;
use std::sync::Arc;

use anyhow::anyhow;
use console::{Term, style};
use nirvana_core::Nirvana;
use secrecy::ExposeSecret;
use tracing::error;

use crate::cli::ServeArgs;
use crate::web;

pub(crate) async fn run(args: ServeArgs) -> anyhow::Result<()> {
    let nirvana = Nirvana::new().await?;
    if args.key || args.rotate_key {
        let key = if args.rotate_key {
            nirvana.rotate_web_key().await?
        } else {
            nirvana.web_key().await?
        };
        Term::stdout().write_line(key.expose_secret())?;
        return Ok(());
    }

    let port = nirvana.port().await?;
    let listener = web::bind(port).await.map_err(|e| match e.kind() {
        ErrorKind::AddrInUse => {
            anyhow!("{e}, set another one with `nirvana config set core.port <port>`")
        }
        _ => anyhow::Error::new(e).context(format!("could not listen on port {port}")),
    })?;

    let key = nirvana.web_key().await?;
    Term::stdout().write_line(&format!(
        "{} nirvana web at {}",
        style("Serving").green(),
        style(if args.with_key {
            web::keyed_url(port, web::HOME, &key)
        } else {
            web::url(port)
        })
        .bold(),
    ))?;

    web::run(listener, Arc::new(nirvana), key, async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            error!("could not listen for ctrl-c: {e}");
        }
    })
    .await?;

    Ok(())
}
