use clap::Parser as ClapParser;
use colored::Colorize;

#[derive(ClapParser)]
#[command(name = "sankode-studio")]
#[command(author = "tovganesh")]
#[command(version = "0.1.0")]
#[command(about = "॥ सङ्कोड वेधशाला ॥ - Minimal IDE for Sankode and Sanskript", long_about = None)]
struct Cli {
    /// Port to bind the IDE web server to
    #[arg(short, long, default_value_t = 4040)]
    port: u16,

    /// Do not automatically open browser
    #[arg(long)]
    no_open: bool,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = sankode_studio::serve(cli.port, !cli.no_open) {
        eprintln!("{} Failed to bind server to port {}: {}", "दोषः:".red().bold(), cli.port, e);
        std::process::exit(1);
    }
}
