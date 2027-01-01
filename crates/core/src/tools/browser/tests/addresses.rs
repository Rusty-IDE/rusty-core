//! Only pages on this computer.

use crate::tools::PageAddress;

#[test]
fn pages_on_this_computer_have_a_port() {
    let port = |text| PageAddress::new(text).map(|address| address.port());
    assert_eq!(port("http://localhost:3000/login?a=1#b"), Ok(3000));
    assert_eq!(port("http://localhost/"), Ok(80));
    assert_eq!(port("https://127.0.0.1/"), Ok(443));
    assert_eq!(port("http://[::1]:8080/"), Ok(8080));
    assert_eq!(port("http://shop.localhost:5173/"), Ok(5173));
}

#[test]
fn everything_else_is_refused() {
    let others = [
        "https://example.com/",
        "http://localhost.example.com/",
        "http://localhost@example.com/",
        "http://192.168.1.1/",
        "http://0.0.0.0:3000/",
        "file:///etc/passwd",
        "chrome://settings",
        "javascript://localhost/%0aalert(1)",
        "localhost:3000",
        "not an address",
    ];
    for address in others {
        assert!(PageAddress::new(address).is_err(), "{address}");
    }
}
