use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) fn inspect(f: &mut Fields) -> anyhow::Result<()> {
    layout!(
        f,
        // One marker byte precedes the instance ID. This is the detailed 0xD9 report.
        metrics_marker: marker(1),
        instance: u32,
        // The OS version uses three full words. Client build numbers are supplied in other
        // packets.
        os_major: u32,
        os_minor: u32,
        os_revision: u32,
        // A byte selects the CPU vendor. Family, model and reported speed use four bytes
        // each.
        cpu_vendor: u8,
        cpu_family: u32,
        cpu_model: u32,
        cpu_speed: u32,
        cpu_count: u8,
        memory: u32,
        // Screen dimensions in pixels followed by display depth in bits per pixel.
        screen_width: u32,
        screen_height: u32,
        screen_depth: u32,
        directx_major: u16,
        directx_minor: u16,
        // Adapter name in a fixed UTF-16LE slot. The next vendor and device IDs belong to the
        // adapter.
        graphics_card: text(128, Text::Little),
        vendor: u32,
        device: u32,
        video_memory: u32,
        // Client distribution and installation indicators occupy one byte apiece. Preserve
        // the final fixed language and padding slots.
        distribution: u8,
        running: u8,
        installed: u8,
        partial: u8,
        language: text(8, Text::Little),
        reserved: reserved(64)
    );
    Ok(())
}
