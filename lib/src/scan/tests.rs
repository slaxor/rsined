use std::thread;
use std::time::{Duration, Instant};

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);

/// A shell script in place of nmap; rsined's arguments are its `$@`.
fn stand_in(script: &str) -> Vec<String> {
    ["sh", "-c", script, "nmap"].map(Into::into).into()
}

fn order() -> Order {
    Order::new("10.0.0.0/24", "-sn").expect("a valid order")
}

/// Everything a scan sends until it ends.
fn run(command: &[String], order: Order) -> Vec<Message> {
    let mut scan = Scan::start(command, order).expect("it starts");
    let mut messages = Vec::new();
    let start = Instant::now();
    while !matches!(messages.last(), Some(Message::Ended(_))) {
        assert!(start.elapsed() < PATIENCE, "still running: {messages:?}");
        messages.extend(scan.messages());
        thread::sleep(Duration::from_millis(5));
    }
    messages
}

#[test]
fn orders_take_what_nmap_takes_for_targets() {
    let cases = [
        ("10.0.0.0/24 nas.lan", "-sn", Ok(2)),
        ("10.0.0-3.1,5 fe80::1%eth0", "", Ok(2)),
        ("  ", "-sn", Err("Name a network")),
        ("-oN/etc/passwd", "-sn", Err("not a network")),
        ("$(reboot)", "-sn", Err("not a network")),
        ("10.0.0.1", "--script \"a", Err("unfinished quotes")),
    ];
    for (targets, options, want) in cases {
        match (Order::new(targets, options), want) {
            (Ok(order), Ok(count)) => assert_eq!(order.targets.len(), count, "{targets}"),
            (Err(e), Err(part)) => assert!(e.contains(part), "{targets}: {e}"),
            (got, _) => panic!("{targets}: {got:?}"),
        }
    }
}

#[test]
fn targets_that_have_a_place_on_the_page() {
    let cases = [
        ("10.0.0.7/24", Some("10.0.0.0/24")),
        ("10.0.0.7/32", Some("10.0.0.7")),
        ("fd00::1", Some("fd00::1")),
        ("nas.lan", None),
        ("10.0.0.1-9", None),
    ];
    for (target, want) in cases {
        let nodes = Order::new(target, "").expect(target).nodes();
        let got = nodes.first().map(ToString::to_string);
        assert_eq!(got.as_deref(), want, "{target}");
    }
}

#[test]
fn nmap_gets_its_arguments() {
    let cases = [
        (
            "10.0.0.1",
            "-sV --script 'a b'",
            "-sV|--script|a b|10.0.0.1",
        ),
        ("fd00::1", "-sn", "-sn|-6|fd00::1"),
        ("fd00::1", "-6 -sn", "-6|-sn|fd00::1"),
    ];
    for (targets, options, want) in cases {
        let arguments = Order::new(targets, options)
            .and_then(|order| order.arguments())
            .expect(targets);
        let want = format!("-oX|-|--stats-every|1s|{want}");
        assert_eq!(arguments.join("|"), want);
    }
}

#[test]
fn how_a_scan_ends() {
    let done = r#"echo '<nmaprun><runstats><finished timestr="now"/></runstats></nmaprun>'"#;
    let cases = [
        ("fine", done.to_owned(), Ok(())),
        ("a warning, but fine", format!("echo careful >&2; {done}"), Ok(())),
        (
            "nmap refuses",
            "printf 'You requested a scan type which requires root privileges.\\nQUITTING!\\n' >&2; exit 1".into(),
            Err("You requested a scan type which requires root privileges."),
        ),
        ("no word", "exit 3".into(), Err("exit status: 3")),
        ("nothing at all", "true".into(), Err("it ended early")),
        ("not XML", "echo '<!nonsense>'".into(), Err("nmap's output")),
    ];
    for (name, script, want) in cases {
        let messages = run(&stand_in(&script), order());
        let Some(Message::Ended(result)) = messages.last() else {
            panic!("{name}: no end");
        };
        match (result, want) {
            (Ok(()), Ok(())) => {}
            (Err(e), Err(part)) => assert!(e.starts_with(part), "{name}: {e}"),
            _ => panic!("{name}: {result:?}"),
        }
    }
}

#[test]
fn a_missing_nmap_is_named() {
    let command = ["no-such-nmap".to_owned()];
    let result = Scan::start(&command, order());
    let e = result.err().expect("nothing to start");
    assert!(e.starts_with("no-such-nmap: "), "{e}");
}

#[test]
fn hosts_arrive_while_nmap_is_still_running() {
    let script = r#"
        echo '<nmaprun><host><status state="up"/><address addr="10.0.0.1" addrtype="ipv4"/></host>'
        exec sleep 60"#;
    let mut scan = Scan::start(&stand_in(script), order()).expect("it starts");
    let start = Instant::now();
    let mut messages = Vec::new();
    while messages.is_empty() {
        assert!(start.elapsed() < PATIENCE, "no host");
        messages = scan.messages();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        matches!(messages[..], [Message::Event(Event::Found(_))]),
        "{messages:?}"
    );
}

#[test]
fn the_agent_gets_exactly_the_users_scans() {
    let source = r#"
command ssh taz nmap
any  "Services"        -T4 -sV
host "Vulnerabilities" --script "vuln and not external"
"#;
    let profiles = Profiles::parse(source).expect("valid");
    let want = r#"[nmap]
why = to find the devices on your network
does = it contacts the addresses this page names and lists what answers.
run = direct
command = ssh taz nmap
call = -oX - --stats-every 1s -T4 -sV [-6] {targets}
call = -oX - --stats-every 1s --script "vuln and not external" [-6] {targets}
"#;
    assert_eq!(agent_section(&profiles), want);
}

#[test]
fn which_own_networks_are_proposed() {
    let cases = [
        ("192.168.178.20/24", true),
        ("10.0.16.1/20", true),
        ("10.42.0.0/16", false),
        ("10.0.0.1/32", false),
        ("127.0.0.1/24", false),
        ("169.254.3.4/24", false),
        ("fd00::1/64", false),
    ];
    for (net, want) in cases {
        assert_eq!(is_proposed(&net.parse().expect(net)), want, "{net}");
    }
}
