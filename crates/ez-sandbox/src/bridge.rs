//! The way from the network inside the sandbox to the proxy outside of it, over a socket that is a file. Inside
//! there is only a network of its own, on which nothing else of this computer answers.

use std::io;
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

/// Outside: leads every connection to the socket on to the proxy's port. Ends with the process.
pub(crate) fn to_proxy(socket: &UnixListener, port: u16) {
    for inside in socket.incoming().flatten() {
        thread::spawn(move || {
            if let Ok(proxy) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
                carry(&proxy, &inside);
            }
        });
    }
}

/// Inside: leads every connection to the proxy's port on to the socket. Ends with the process.
pub(crate) fn to_socket(port: &TcpListener, socket: &Path) {
    for command in port.incoming().flatten() {
        let socket = socket.to_path_buf();
        thread::spawn(move || {
            if let Ok(outside) = UnixStream::connect(socket) {
                carry(&command, &outside);
            }
        });
    }
}

/// Carries both directions until both have ended.
fn carry(one: &TcpStream, other: &UnixStream) {
    let (mut from_one, mut to_one, mut from_other, mut to_other) = (one, one, other, other);
    thread::scope(|scope| {
        scope.spawn(move || {
            let _ = io::copy(&mut from_one, &mut to_other);
            let _ = to_other.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut from_other, &mut to_one);
        let _ = to_one.shutdown(Shutdown::Write);
    });
}

#[cfg(test)]
mod tests {
    use super::{to_proxy, to_socket};
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn a_request_reaches_the_proxy_and_its_answer_comes_back() -> std::io::Result<()> {
        let file = std::env::temp_dir().join(format!("ez-bridge-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let proxy = TcpListener::bind("127.0.0.1:0")?;
        let inside = TcpListener::bind("127.0.0.1:0")?;
        let (proxy_port, inside_port) = (proxy.local_addr()?.port(), inside.local_addr()?.port());
        let socket = UnixListener::bind(&file)?;
        thread::spawn(move || to_proxy(&socket, proxy_port));
        let path = file.clone();
        thread::spawn(move || to_socket(&inside, &path));
        let answering = thread::spawn(move || -> std::io::Result<String> {
            let (mut stream, _) = proxy.accept()?;
            let mut asked = String::new();
            stream.read_to_string(&mut asked)?;
            stream.write_all(b"answer")?;
            Ok(asked)
        });
        let mut command = TcpStream::connect(("127.0.0.1", inside_port))?;
        command.write_all(b"question")?;
        command.shutdown(Shutdown::Write)?;
        let mut answer = String::new();
        command.read_to_string(&mut answer)?;
        assert_eq!(answer, "answer");
        assert!(
            answering
                .join()
                .is_ok_and(|asked| asked.is_ok_and(|asked| asked == "question"))
        );
        std::fs::remove_file(&file)
    }
}
