//! Reading the sources of Java libraries.

use std::{fs, io::Write};

use flate2::{write::DeflateEncoder, Compression};

use super::bench;

/// An archive with these files, all deflated.
fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut archive, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let packed = deflated(text);
        let about = [
            &[20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0][..],
            &size(packed.len()),
            &size(text.len()),
            &size(name.len())[..2],
            &[0, 0],
        ]
        .concat();
        let at = size(archive.len());
        let name = name.as_bytes();
        archive.extend([b"PK\x03\x04", &about[..], name, &packed].concat());
        list.extend([b"PK\x01\x02", &[20, 0][..], &about, &[0; 10], &at, name].concat());
    }
    let count = size(files.len());
    let end = [
        b"PK\x05\x06",
        &[0, 0, 0, 0][..],
        &count[..2],
        &count[..2],
        &size(list.len()),
        &size(archive.len()),
        &[0, 0],
    ]
    .concat();
    [archive, list, end].concat()
}

fn deflated(text: &str) -> Vec<u8> {
    let mut packer = DeflateEncoder::new(Vec::new(), Compression::default());
    packer.write_all(text.as_bytes()).expect("it is in memory");
    packer.finish().expect("it is in memory")
}

fn size(size: usize) -> [u8; 4] {
    u32::try_from(size).expect("it is small").to_le_bytes()
}

#[tokio::test]
async fn the_sources_of_a_java_library_are_unpacked() {
    let gradle = "dependencies { implementation(\"org.my:lib:1.2.0\") }";
    let bench = bench(&[("build.gradle.kts", gradle)], &[]);
    let maven = bench.home.path().join(".m2/repository/org/my/lib/1.2.0");
    fs::create_dir_all(&maven).expect("it is writable");
    let name = "library:org.my:lib/org/my/A.java";
    let missing = bench.read(name).await.expect_err("there are no sources");
    assert!(missing.contains("mvn dependency:get"), "{missing}");

    let file = maven.join("lib-1.2.0-sources.jar");
    let packed = archive(&[("org/my/A.java", "class A {}"), ("../../out.java", "x")]);
    fs::write(&file, packed).expect("it is writable");
    assert_eq!(bench.read(name).await.as_deref(), Ok("class A {}"));

    fs::write(file, "no archive").expect("it is writable");
    let broken = bench.read(name).await.expect_err("it is broken");
    assert!(broken.contains("the archive cannot be read"), "{broken}");
}
