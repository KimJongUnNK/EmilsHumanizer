//! Zufall und Satzbaupläne wie in Python: gleicher Seed, gleiche Auswahl.

use humanizer_core::mt::PyRandom;
use humanizer_core::text::{self as h, PoolEntry};
use serde_json::Value;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn fixture(name: &str) -> Value {
    let path = root().join("core/tests/fixtures").join(name);
    let raw = std::fs::read(&path).unwrap();
    if name.ends_with(".gz") {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&raw[..]), &mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    } else {
        serde_json::from_slice(&raw).unwrap()
    }
}

#[test]
fn mersenne_twister_wie_python() {
    let f = fixture("zufall.json");
    for case in f["getrandbits32"].as_array().unwrap() {
        let mut r = PyRandom::new(case["seed"].as_u64().unwrap());
        for v in case["values"].as_array().unwrap() {
            assert_eq!(r.getrandbits(32), v.as_u64().unwrap());
        }
    }
    for case in f["shuffle"].as_array().unwrap() {
        let mut r = PyRandom::new(case["seed"].as_u64().unwrap());
        let mut items: Vec<u64> = (0..case["n"].as_u64().unwrap()).collect();
        r.shuffle(&mut items);
        let want: Vec<u64> = case["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(items, want, "shuffle seed {} n {}", case["seed"], case["n"]);
    }
    for case in f["randbelow"].as_array().unwrap() {
        let mut r = PyRandom::new(case["seed"].as_u64().unwrap());
        for pair in case["values"].as_array().unwrap() {
            assert_eq!(
                r.randbelow(pair[0].as_u64().unwrap()),
                pair[1].as_u64().unwrap()
            );
        }
    }
}

fn group_pool(group: &str) -> Vec<PoolEntry> {
    h::paragraph_pool(&humanizer_core::store::load_texts(
        &root().join("beispieltexte").join(group),
    ))
}

#[test]
fn satzbauplaene_wie_python() {
    let f = fixture("plaene.json.gz");
    let mut pools = std::collections::BTreeMap::new();
    for (style, _) in humanizer_core::consts::STYLES {
        let pool: Vec<PoolEntry> = h::style_groups(style)
            .iter()
            .flat_map(|g| group_pool(g))
            .collect();
        assert_eq!(
            pool.len() as u64,
            f["pool_sizes"][style].as_u64().unwrap(),
            "Poolgröße {style}"
        );
        pools.insert(style.to_string(), pool);
    }
    let own: Vec<String> = f["own_pool"]["texts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    let own_pool = h::paragraph_pool(&own);
    let want: Vec<PoolEntry> = serde_json::from_value(f["own_pool"]["pool"].clone()).unwrap();
    assert_eq!(own_pool, want);
    let mut n = 0;
    for case in f["plans"].as_array().unwrap() {
        let paragraph = case["paragraph"].as_str().unwrap();
        let mut rng = PyRandom::new(case["seed"].as_u64().unwrap());
        let (plan, example) = if case.get("own").is_some() {
            h::sentence_plan(
                paragraph,
                &own_pool,
                &mut rng,
                case["strict"].as_bool().unwrap(),
            )
        } else {
            let style = case["style"].as_str().unwrap();
            h::sentence_plan(paragraph, &pools[style], &mut rng, style == "Akademisch")
        };
        let want: Vec<i64> = case["plan"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(
            plan,
            want,
            "Plan für {}",
            &paragraph[..paragraph.len().min(60)]
        );
        assert_eq!(example, case["example"].as_str().unwrap());
        n += 1;
    }
    assert!(n >= 100);
}
