plugin_toolkit::instrument::bootstrap!();

fn main() -> plugin_toolkit::anyhow::Result<()> {
    plugin_toolkit::plugin::PluginServer::named("libation", plugin_toolkit::plugin_version!())
        .service(libation::LibationBackend::new("libation"))
        .media(libation::media::LibationMedia)
        .instance_config::<libation::media::LibationInstance>()
        .serve()
}
