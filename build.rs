fn main() {
    // Die Texte werden von einem Makro eingelesen, das Cargo nichts davon sagt. Ohne
    // diese Zeile bliebe nach einer Änderung der alte Text in der App.
    println!("cargo::rerun-if-changed=locales");
}
