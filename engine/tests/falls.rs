//! Runs the program itself, because only a graphics card lets water fall.

use std::{
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SCENE: &str = r##"{
    "name": "Falls",
    "camera": { "position": [0, 3, 8], "target": [0, 1, 0] },
    "lights": [{ "type": "sun", "direction": [-1, -1, -0.5], "color": "#ffffff", "brightness": 1 }],
    "materials": { "soil": { "color": "#775533" }, "black": { "color": "#111111" } },
    "objects": [
        { "name": "bank", "material": "soil", "shape": { "type": "terrain", "size": [6, 4], "height": 0.3,
            "shelves": [{ "at": [-1.8, 0], "size": [2.2, 2.4], "height": 1.6 }],
            "streams": [{ "path": [[-2.4, 0], [-1.6, 0], [-0.4, 0]], "width": 0.9, "depth": 0.12 }] } },
        { "name": "pool", "shape": { "type": "water", "size": [5.98, 0.8, 3.98], "color": "#74d2c2", "clear": 3,
            "springs": [{ "at": [-2.2, 0], "flow": 0.1 }] } },
        { "name": "fog machine", "on": "bank", "material": "black", "position": [1.5, 1, 0],
            "shape": { "type": "mister", "amount": 1, "speed": 1, "lasts": 6 } }
    ]
}"##;

#[test]
fn water_falls_off_a_ledge_and_none_is_lost() {
    let scene = std::env::temp_dir().join(format!("falls-{}.json", std::process::id()));
    std::fs::write(&scene, SCENE).unwrap();
    let mut engine = Command::new(env!("CARGO_BIN_EXE_terrarium-engine"))
        .arg("--preview")
        .arg(&scene)
        .env("TERRARIUM_TIMES", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It waits until somebody has taken its pictures.
    let mut pictures = engine.stdout.take().unwrap();
    std::thread::spawn(move || {
        let mut some = [0; 65536];
        while pictures.read(&mut some).is_ok_and(|count| count > 0) {}
    });
    let (tell, hear) = std::sync::mpsc::channel();
    let words = BufReader::new(engine.stderr.take().unwrap());
    std::thread::spawn(move || {
        for line in words.lines().map_while(Result::ok) {
            if tell.send(line).is_err() {
                break;
            }
        }
    });
    let (mut said, mut counts) = (Vec::new(), Vec::new());
    let end = Instant::now() + Duration::from_secs(60);
    while counts.len() < 5
        && let Ok(line) = hear.recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        if line.contains("drops fall") {
            let numbers = line.split([' ', ',']).filter_map(|word| word.parse().ok());
            counts.push(numbers.collect::<Vec<f32>>());
        }
        said.push(line);
    }
    let _ = engine.kill();
    let _ = engine.wait();
    let _ = std::fs::remove_file(&scene);
    let said = said.join("\n");
    if said.contains("Unable to find a GPU") {
        eprintln!("There is no graphics card here to test this on.");
        return;
    }
    assert!(!said.contains("ERROR") && !said.contains("panicked"), "{said}");
    let Some([drops, _, bubbles, puffs, drift, there, wanted]) = counts.get(4).map(Vec::as_slice) else {
        panic!("it said too little: {said}");
    };
    assert!(*drops > 100.0, "only {drops} drops fell");
    assert!(*bubbles > 50.0, "only {bubbles} bubbles");
    assert!(*puffs > 20.0, "only {puffs} puffs of fog");
    assert!(drift.abs() < 1.0, "there is {drift} % too much water");
    assert!(*wanted > 1.0, "a full pool would only hold {wanted}");
    assert!((there / wanted - 1.0).abs() < 0.01, "the pool holds {there} instead of {wanted}");
}
