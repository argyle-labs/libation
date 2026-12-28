plugin_toolkit::instrument::bootstrap!();

#[allow(unused_imports)]
use libation::tools as _;

fn main() -> plugin_toolkit::anyhow::Result<()> {
    plugin_toolkit::plugin::Plugin::named("libation")
        .tools(["libation."])
        .service(libation::LibationBackend::new("libation"))
        .serve()
}
