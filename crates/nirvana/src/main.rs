use tracing::error;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod about;
mod cli;
mod errors;
mod gui;
mod time;
mod tokens;
mod web;

fn main() {
    match nirvana_core::file_layer() {
        Ok(layer) => tracing_subscriber::registry().with(layer).init(),
        Err(e) => eprintln!(
            "{} logging disabled: {e}",
            console::Style::new().bold().yellow().apply_to("warning:")
        ),
    }

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        error!("{info}");
        default_hook(info);
    }));

    let result = if std::env::args_os().len() == 1 {
        crate::gui::run()
    } else {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)
            .and_then(|runtime| runtime.block_on(crate::cli::run()))
    };

    if let Err(e) = result {
        if e.downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe)
        {
            return;
        }
        error!("{e:#}");
        eprintln!(
            "{} {e:#}",
            console::Style::new().bold().red().apply_to("error:")
        );
        std::process::exit(1);
    }
}
