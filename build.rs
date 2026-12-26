/// Reports go to the public relay in report-relay.txt, see report-relay/.
/// Without it a private build can post straight to the Discord webhook in
/// report-webhook.txt, which git ignores. Without both the Send button stays off.
fn reports() {
    println!("cargo:rerun-if-changed=report-relay.txt");
    println!("cargo:rerun-if-changed=report-webhook.txt");
    if let Ok(text) = std::fs::read_to_string("report-relay.txt") {
        let url = text.trim();
        assert!(
            url.starts_with("https://")
                && !url.contains("discord")
                && url.bytes().all(|c| c.is_ascii_alphanumeric() || b":/.-_".contains(&c)),
            "report-relay.txt must hold the address of the relay"
        );
        println!("cargo:rustc-env=QUANT_REPORT_URL={url}");
        return;
    }
    let Ok(text) = std::fs::read_to_string("report-webhook.txt") else {
        return;
    };
    let url = text.trim();
    let path = url
        .strip_prefix("https://discord.com/api/webhooks/")
        .expect("report-webhook.txt must hold a Discord webhook address");
    assert!(
        path.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'-' | b'_')),
        "report-webhook.txt must hold one plain webhook address"
    );
    println!("cargo:rustc-env=QUANT_REPORT_URL={url}");
}
fn main() {
    reports();
    println!("cargo:rerun-if-changed=src/native/desktop.cpp");
    println!("cargo:rerun-if-changed=src/native/surface.cpp");
    println!("cargo:rerun-if-changed=src/native/pulse.cpp");
    println!("cargo:rerun-if-changed=src/native/limiter.cpp");
    println!("cargo:rerun-if-changed=src/native/nvEncodeAPI.h");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    #[cfg(windows)]
    {
        let mut build = cc::Build::new();
        build
            .cpp(true)
            .file("src/native/desktop.cpp")
            .file("src/native/surface.cpp")
            .file("src/native/pulse.cpp")
            .file("src/native/limiter.cpp")
            .flag_if_supported("/utf-8")
            .flag_if_supported("/std:c++20")
            .flag_if_supported("/EHsc")
            .flag_if_supported("/bigobj");
        // C++/WinRT headers for Windows.Graphics.Capture ship with the Windows SDK.
        let kits = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\Include");
        let mut versions: Vec<_> = std::fs::read_dir(kits)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        versions.sort();
        if let Some(dir) = versions
            .into_iter()
            .rev()
            .map(|v| v.join("cppwinrt"))
            .find(|d| d.join(r"winrt\Windows.Graphics.Capture.h").exists())
        {
            build.include(dir);
        }
        build.compile("desktop");
        for lib in [
            "d3d11",
            "dxgi",
            "pdh",
            "advapi32",
            "iphlpapi",
            "ws2_32",
            "shell32",
            "uuid",
            "user32",
            "gdi32",
            "gdiplus",
            "ole32",
            "mfplat",
            "mfuuid",
            "strmiids",
            "windowsapp",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
        winresource::WindowsResource::new()
            .set_icon("icon.ico")
            // Windows only allows the layered wallpaper window in apps that declare this.
            .set_manifest(include_str!("app.manifest"))
            .set("ProductName", "Game Addons")
            .set("FileDescription", "Game Addons")
            .set("OriginalFilename", "Game Addons.exe")
            .compile()
            .unwrap();
    }
}
