// Статическая замена Win10-API: библиотека win7static собрана отдельно
// (rust/win7static) и лежит в C:\shared\rust\lib32|lib64.
// Импорт из bcryptprimitives.dll и api-ms-win-core-synch-l1-2-0.dll
// разрешается локальными символами, внешние DLL не нужны.
fn main() {
    // манифест совместимости: убирает окно «программа установлена неправильно»
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:C:\\shared\\rust\\app.manifest");
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if arch == "x86" {
        println!("cargo:rustc-link-search=native=C:\\shared\\rust\\lib32");
        println!("cargo:rustc-link-lib=static=win7static");
        for name in [
            "__imp__ProcessPrng@8",
            "__imp__WaitOnAddress@16",
            "__imp__WakeByAddressSingle@4",
            "__imp__WakeByAddressAll@4",
        ] {
            println!("cargo:rustc-link-arg=/INCLUDE:{}", name);
        }
    } else {
        println!("cargo:rustc-link-search=native=C:\\shared\\rust\\lib64");
        println!("cargo:rustc-link-lib=static=win7static");
        for name in [
            "__imp_ProcessPrng",
            "__imp_WaitOnAddress",
            "__imp_WakeByAddressSingle",
            "__imp_WakeByAddressAll",
        ] {
            println!("cargo:rustc-link-arg=/INCLUDE:{}", name);
        }
    }
}
