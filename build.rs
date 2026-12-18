use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=data/lira.rc");
    println!("cargo:rerun-if-changed=data/lira.ico");
    if std::env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-gnu") {
        return;
    }

    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("lira.o");
    let status = Command::new("windres")
        .args(["-I", "data", "-O", "coff", "data/lira.rc", "-o"])
        .arg(&out)
        .status()
        .expect("Se necesita windres de MSYS2 UCRT64 para el icono de Lira");
    assert!(
        status.success(),
        "No se pudo compilar el recurso de Windows"
    );
    println!("cargo:rustc-link-arg-bin=lira={}", out.display());
}
