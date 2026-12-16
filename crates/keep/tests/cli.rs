//! The terminal client, run the way a person runs it: inside a terminal.
//!
//! The terminal is a PTY of the test's own — ConPTY on Windows — and what the
//! client draws into it is read back through libghostty-vt, the same grid the
//! daemon keeps. So this goes through everything a person's keystroke does:
//! the client's raw mode (a console's VT mode on Windows), the socket or pipe,
//! the daemon, the tab's shell, and back.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use keep_vt::Terminal;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn keep_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_keep"))
}

/// The daemon built beside the client.
fn keepd_bin() -> PathBuf {
    keep_bin().with_file_name(format!("keepd{}", std::env::consts::EXE_SUFFIX))
}

/// An address of the test's own: nothing a person has open is touched.
fn address() -> String {
    #[cfg(unix)]
    return format!("/tmp/keep-cli-test-{}.sock", std::process::id());
    #[cfg(windows)]
    return format!(r"\\.\pipe\keep-cli-test-{}", std::process::id());
}

fn with_test_env(cmd: &mut CommandBuilder, socket: &str) {
    cmd.env("KEEP_SOCKET", socket);
    cmd.env("KEEPD_BIN", keepd_bin().display().to_string());
    #[cfg(unix)]
    cmd.env("SHELL", "/bin/sh");
    #[cfg(windows)]
    cmd.env("KEEP_SHELL", "powershell.exe -NoLogo -NoProfile");
}

/// The command that proves the shell ran, and what it prints.
fn marker() -> (&'static [u8], &'static str) {
    #[cfg(unix)]
    return (b"echo cli-$((6*7))\r", "cli-42");
    #[cfg(windows)]
    return (b"Write-Output ('cli-' + (6*7))\r", "cli-42");
}

fn shows_prompt(screen: &str) -> bool {
    #[cfg(unix)]
    return screen.contains('$') || screen.contains('#');
    #[cfg(windows)]
    return screen.contains("PS ") && screen.contains('>');
}

struct Screen {
    grid: Arc<Mutex<Terminal>>,
}

impl Screen {
    fn text(&self) -> String {
        self.grid.lock().ok().and_then(|g| g.text().ok()).unwrap_or_default()
    }

    fn wait_for(&self, timeout: Duration, cond: impl Fn(&str) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if cond(&self.text()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

#[test]
fn the_client_attaches_runs_a_command_and_detaches() {
    let socket = address();

    // The daemon is started here rather than by the client, so the test owns
    // it and ends it.
    let mut daemon = std::process::Command::new(keepd_bin())
        .env("KEEP_SOCKET", &socket)
        .env(if cfg!(windows) { "KEEP_SHELL" } else { "SHELL" }, if cfg!(windows) {
            "powershell.exe -NoLogo -NoProfile"
        } else {
            "/bin/sh"
        })
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("start keepd");

    let pty = native_pty_system()
        .openpty(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })
        .expect("openpty");
    let mut cmd = CommandBuilder::new(keep_bin());
    cmd.arg("cli-test");
    with_test_env(&mut cmd, &socket);
    let mut client = pty.slave.spawn_command(cmd).expect("spawn keep");
    drop(pty.slave);

    let mut writer = pty.master.take_writer().expect("writer");
    let mut reader = pty.master.try_clone_reader().expect("reader");
    let grid = Arc::new(Mutex::new(Terminal::new(100, 30).expect("grid")));
    // The grid answers what the client's terminal is asked — ConPTY asks
    // where the cursor is before it shows anything — the way a terminal would.
    grid.lock().unwrap().answer_queries().expect("answers");
    let replies: Arc<Mutex<Vec<u8>>> = Arc::default();
    {
        let grid = Arc::clone(&grid);
        let replies = Arc::clone(&replies);
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut g = grid.lock().unwrap();
                        g.write(&buf[..n]);
                        replies.lock().unwrap().extend(g.take_replies());
                    }
                }
            }
        });
    }
    let screen = Screen { grid };
    let send = |writer: &mut Box<dyn Write + Send>, bytes: &[u8]| {
        writer.write_all(bytes).unwrap();
        writer.flush().unwrap();
    };
    // Hand the answers back as they are made.
    let answer = |writer: &mut Box<dyn Write + Send>| {
        let pending = std::mem::take(&mut *replies.lock().unwrap());
        if !pending.is_empty() {
            send(writer, &pending);
        }
    };

    let deadline = Instant::now() + Duration::from_secs(30);
    let mut prompt = false;
    while Instant::now() < deadline {
        answer(&mut writer);
        if shows_prompt(&screen.text()) {
            prompt = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(prompt, "the attached shell never showed a prompt: {:?}", screen.text());

    let (command, expected) = marker();
    send(&mut writer, command);
    let ran = {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = false;
        while Instant::now() < deadline {
            answer(&mut writer);
            if screen.text().contains(expected) {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        seen
    };
    assert!(ran, "the command never ran through the client: {:?}", screen.text());

    // Ctrl-\ detaches; the client says so and leaves.
    send(&mut writer, b"\x1c");
    assert!(
        screen.wait_for(Duration::from_secs(10), |s| s.contains("detached from cli-test")),
        "the client did not detach: {:?}",
        screen.text()
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut exited = false;
    while Instant::now() < deadline {
        if let Ok(Some(_)) = client.try_wait() {
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(exited, "the client is still running after detaching");

    // The workspace is still there: detaching left it running.
    let listed = std::process::Command::new(keep_bin())
        .arg("ls")
        .env("KEEP_SOCKET", &socket)
        .env("KEEPD_BIN", keepd_bin())
        .output()
        .expect("keep ls");
    let listing = String::from_utf8_lossy(&listed.stdout);
    assert!(listing.contains("cli-test"), "the workspace did not outlive the client: {listing}");

    daemon.kill().ok();
    daemon.wait().ok();
    #[cfg(unix)]
    std::fs::remove_file(&socket).ok();
}

/// A phone's tab (`keep ponte --cede`, docs/android.md, "O tamanho da aba"): the Mac never changes. While a window here
/// shows the tab, it keeps its size, used or left alone, and the phone is told the grid to draw (`Fit`); with the tab
/// hidden here, it has the phone's width. In 0.3.257 to 0.3.260 a Mac left alone for 15 s gave the phone the size, and
/// in 0.3.261 to 0.3.265 the phone always had it: either way the window here narrowed.
#[cfg(target_os = "macos")]
#[test]
fn a_janela_do_mac_nao_muda_com_o_celular_na_aba() {
    use keep_proto::{ClientMsg, ServerMsg, TAB_ANY};
    use std::process::{Command, Stdio};

    // Ended however the test ends: one left running holds what it inherited, the build lock among it.
    struct Mata(std::process::Child);
    impl Drop for Mata {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let socket = format!("/tmp/keep-cede-test-{}.sock", std::process::id());
    let _daemon = Mata(
        Command::new(keepd_bin())
            .env("KEEP_SOCKET", &socket)
            .env("SHELL", "/bin/sh")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start keepd"),
    );
    let conecta = || keep_proto::net::connect(std::path::Path::new(&socket));
    let fim = Instant::now() + Duration::from_secs(10);
    let mut mac = loop {
        match conecta() {
            Ok(s) => break s,
            Err(e) if Instant::now() > fim => panic!("keepd did not listen: {e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };

    // The Mac's window on the tab, at 120×40.
    ClientMsg::Attach { workspace: "cede".into(), tab: TAB_ANY, cols: 120, rows: 40 }.write(&mut mac).unwrap();
    let tab = loop {
        match ServerMsg::read(&mut mac) {
            Ok(Some(ServerMsg::Attached { tab })) => break tab,
            Ok(Some(_)) => {}
            outro => panic!("no attach: {outro:?}"),
        }
    };
    let mut lido = mac.try_clone().unwrap();
    std::thread::spawn(move || std::io::copy(&mut lido, &mut std::io::sink()));
    let grade = || -> Option<(u16, u16)> {
        let mut s = conecta().ok()?;
        ClientMsg::List5.write(&mut s).ok()?;
        let Ok(Some(ServerMsg::Workspaces5(_, lista))) = ServerMsg::read(&mut s) else { return None };
        let aba = lista.iter().find(|w| w.name == "cede")?.tabs.iter().find(|t| t.id == tab)?;
        Some((aba.cols, aba.rows))
    };
    let espera = |quer: (u16, u16), o_que: &str| {
        let fim = Instant::now() + Duration::from_secs(5);
        while grade() != Some(quer) {
            assert!(Instant::now() < fim, "{o_que}: the tab is at {:?}, not {quer:?}", grade());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    espera((120, 40), "the Mac's window");
    // Written down as the app's client is (`cede::anota`): the file `mostra` says whether the tab is on the screen.
    let vistas = std::path::Path::new(&socket).with_extension("vistas");
    let mostra = vistas.join("mostra");
    std::fs::create_dir_all(&vistas).unwrap();
    std::fs::write(&mostra, "1").unwrap();
    std::fs::write(vistas.join(std::process::id().to_string()), format!("cede\n{tab}\n{}\n", mostra.display())).unwrap();

    // What `keep restauro acordar` writes of each tab it is called for, hibernating or not.
    let restauro = std::env::temp_dir().join(format!("keep-cede-restauro-{}", std::process::id()));
    let acordou = |o_que: &str| {
        let mostradas = restauro.join("vistas.json");
        let fim = Instant::now() + Duration::from_secs(10);
        while !std::fs::read_to_string(&mostradas).is_ok_and(|t| t.contains("\"cede\"")) {
            assert!(Instant::now() < fim, "{o_que}: a conversation that hibernates there would not come back");
            std::thread::sleep(Duration::from_millis(50));
        }
        std::fs::remove_file(&mostradas).unwrap();
    };

    // The phone's bridge, with this Mac left alone for an hour: it attaches at 40×30.
    let mut ponte = Command::new(keep_bin())
        .args(["ponte", "--cede=0"])
        .env("KEEP_SOCKET", &socket)
        .env("KEEP_CONTINUAR_OCIOSO_S", "3600")
        .env("KEEP_RESTAURO_ESTADO", &restauro)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("keep ponte");
    let mut celular = ponte.stdin.take().unwrap();
    let mut dela = ponte.stdout.take().unwrap();
    let _ponte = Mata(ponte);
    // The grid the phone was last told to draw.
    let dita = Arc::new(Mutex::new(None));
    let anota = Arc::clone(&dita);
    std::thread::spawn(move || {
        let mut marca = vec![0; keep_proto::CEDE_DA_PONTE.len() + keep_proto::MARCA_DA_PONTE.len()];
        dela.read_exact(&mut marca).unwrap();
        while let Ok(Some(msg)) = ServerMsg::read(&mut dela) {
            if let ServerMsg::Fit { cols, rows } = msg {
                *anota.lock().unwrap() = Some((cols, rows));
            }
        }
    });
    ClientMsg::Attach { workspace: "cede".into(), tab, cols: 40, rows: 30 }.write(&mut celular).unwrap();
    acordou("the tab opened on the phone");
    // The window here keeps its size, and the phone draws its grid.
    let fim = Instant::now() + Duration::from_secs(3);
    while Instant::now() < fim {
        assert_eq!(grade(), Some((120, 40)), "the phone looking, the Mac's window on the tab: it narrowed");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(*dita.lock().unwrap(), Some((120, 40)), "the phone was not told the Mac's grid");

    // The tab hidden here (another tab in front), as the app does: the phone's width.
    std::fs::write(&mostra, "0").unwrap();
    ClientMsg::Resize { cols: 0, rows: 0 }.write(&mut mac).unwrap();
    espera((40, 30), "the tab hidden on the Mac");
    let fim = Instant::now() + Duration::from_secs(5);
    while *dita.lock().unwrap() != Some((0, 0)) {
        assert!(Instant::now() < fim, "the phone still draws the Mac's grid: {:?}", dita.lock().unwrap());
        std::thread::sleep(Duration::from_millis(50));
    }
    // Shown again: the Mac's size back at once, and it stays.
    std::fs::write(&mostra, "1").unwrap();
    ClientMsg::Resize { cols: 120, rows: 40 }.write(&mut mac).unwrap();
    espera((120, 40), "the tab shown on the Mac again");
    // The phone away (another screen, the screen off) and back: the Mac's still.
    ClientMsg::Resize { cols: 0, rows: 0 }.write(&mut celular).unwrap();
    ClientMsg::Resize { cols: 40, rows: 30 }.write(&mut celular).unwrap();
    acordou("the phone back on the tab");
    let fim = Instant::now() + Duration::from_secs(2);
    while Instant::now() < fim {
        assert_eq!(grade(), Some((120, 40)), "the phone back on the tab narrowed the Mac's window");
        std::thread::sleep(Duration::from_millis(100));
    }
    // The phone leaves with its keyboard up, the Mac on another tab: the tab does not stay as short as the keyboard left it.
    std::fs::write(&mostra, "0").unwrap();
    ClientMsg::Resize { cols: 0, rows: 0 }.write(&mut mac).unwrap();
    ClientMsg::Resize { cols: 40, rows: 9 }.write(&mut celular).unwrap();
    espera((40, 9), "the keyboard up on the phone");
    drop(celular);
    espera((40, 30), "the tab the phone left with its keyboard up");
    std::fs::remove_dir_all(&vistas).ok();
    std::fs::remove_dir_all(&restauro).ok();
    std::fs::remove_file(&socket).ok();
}
