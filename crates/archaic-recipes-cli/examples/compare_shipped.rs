//! Compare archaic-recipes's ALTO with a shipped pipeline's ALTO for the same pages.
//!
//!   cargo run --release -p archaic-recipes-cli --example compare_shipped -- \
//!     --ours <dir of <pid>.alto.xml> --shipped <dir or .tar/.tar.gz of <pid>.alto.xml> [--subset] [--tol PX] [--max-cer 0.02]
//!
//! Per page: TextBlock and TextLine ids identical, bboxes (HPOS VPOS WIDTH HEIGHT) equal within `--tol` pixels (default 0), mean line-text
//! CER over lines matched by id, missing and extra lines. Line text is the TextLine's String CONTENTs joined by one space; CER is the
//! Levenshtein distance over the shipped length. Exit 0 only if every page is on both sides, ids and geometry are identical and the mean CER
//! is at most `--max-cer`.
//! Ids are compared after the watermark suffix `_wm<N>` is rewritten to `_wm`: the shipped batch runner numbers watermark blocks per shard,
//! this recipe per page, so the number is not part of the comparison.
//! `--subset`: the shipped side is a whole shard (a tar); compare only the pages present in `--ours`.
use clap::Parser;
use quick_xml::{Reader, events::BytesStart};
use std::{collections::BTreeMap, error::Error, fs, io::Read, path::Path};

type Res<T> = Result<T, Box<dyn Error>>;
type Bbox = [f64; 4];
#[derive(Default)]
struct Page {
    blocks: BTreeMap<String, Bbox>,
    lines: BTreeMap<String, (Bbox, String)>,
}

#[derive(Parser)]
#[command(about = "Compare two sets of ALTO pages (ids after _wmN -> _wm, bboxes, line CER)")]
struct Args {
    #[arg(long)]
    ours: String,
    #[arg(long)]
    shipped: String,
    /// Compare only the pages present in --ours
    #[arg(long)]
    subset: bool,
    /// Bbox tolerance in pixels
    #[arg(long, default_value_t = 0.0)]
    tol: f64,
    #[arg(long, default_value_t = 0.02)]
    max_cer: f64,
}

/// `_wm435` -> `_wm`.
fn norm_id(id: &str) -> String {
    let mut out = String::new();
    let mut rest = id;
    while let Some(i) = rest.find("_wm") {
        out.push_str(&rest[..i + 3]);
        rest = rest[i + 3..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out + rest
}

fn lev(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push(
                (prev[j + 1] + 1)
                    .min(cur[j] + 1)
                    .min(prev[j] + usize::from(ca != cb)),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

fn parse(xml: &str) -> Res<Page> {
    use quick_xml::events::Event;
    let attr = |e: &BytesStart, key: &str| -> Option<String> {
        e.attributes()
            .flatten()
            .find(|a| a.key.0 == key)
            .and_then(|a| {
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .ok()
                    .map(|v| v.into_owned())
            })
    };
    let bbox = |e: &BytesStart| -> Bbox {
        ["HPOS", "VPOS", "WIDTH", "HEIGHT"]
            .map(|k| attr(e, k).and_then(|v| v.parse().ok()).unwrap_or(f64::NAN))
    };
    let (mut page, mut rd) = (Page::default(), Reader::from_str(xml));
    let mut line: Option<(String, Bbox, Vec<String>)> = None;
    loop {
        let ev = rd.read_event()?;
        match &ev {
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                "TextBlock" => {
                    page.blocks
                        .insert(norm_id(&attr(e, "ID").unwrap_or_default()), bbox(e));
                }
                "TextLine" => {
                    line = Some((norm_id(&attr(e, "ID").unwrap_or_default()), bbox(e), vec![]));
                }
                "String" => {
                    if let Some(l) = line.as_mut() {
                        l.2.push(attr(e, "CONTENT").unwrap_or_default());
                    }
                }
                _ => {}
            },
            _ => {}
        }
        let ends_line = match &ev {
            Event::End(e) => e.local_name().as_ref() == "TextLine",
            Event::Empty(e) => e.local_name().as_ref() == "TextLine",
            _ => false,
        };
        if ends_line && let Some((id, b, words)) = line.take() {
            page.lines.insert(id, (b, words.join(" ")));
        }
        if matches!(ev, Event::Eof) {
            return Ok(page);
        }
    }
}

/// {pid: ALTO text} from a directory or a tar(.gz) of `<pid>.alto.xml` (any folder inside the tar).
fn load(path: &str) -> Res<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    if Path::new(path).is_dir() {
        for f in fs::read_dir(path)? {
            let f = f?.path();
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            if let Some(pid) = name.strip_suffix(".alto.xml") {
                out.insert(pid.to_string(), fs::read_to_string(&f)?);
            }
        }
    } else {
        let raw = fs::read(path)?;
        let data: Box<dyn Read> = if raw.starts_with(&[0x1f, 0x8b]) {
            Box::new(flate2::read::GzDecoder::new(std::io::Cursor::new(raw)))
        } else {
            Box::new(std::io::Cursor::new(raw))
        };
        for m in tar::Archive::new(data).entries()? {
            let mut m = m?;
            let p = m.path()?.to_string_lossy().into_owned();
            if let Some(pid) = p
                .rsplit('/')
                .next()
                .and_then(|n| n.strip_suffix(".alto.xml"))
            {
                let pid = pid.to_string();
                let mut s = String::new();
                m.read_to_string(&mut s)?;
                out.insert(pid, s);
            }
        }
    }
    Ok(out)
}

fn same_box(a: &Bbox, b: &Bbox, tol: f64) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol) // a NaN never compares equal
}

struct PageResult {
    ids_ok: bool,
    box_ok: bool,
    missing: usize,
    extra: usize,
    matched: usize,
    cer_sum: f64,
}

fn compare_page(ours: &Page, shipped: &Page, tol: f64) -> PageResult {
    let (mut matched, mut cer_sum, mut box_ok) = (0, 0.0, true);
    for (id, (sb, st)) in &shipped.lines {
        if let Some((ob, ot)) = ours.lines.get(id) {
            let (o, s): (Vec<char>, Vec<char>) = (ot.chars().collect(), st.chars().collect());
            matched += 1;
            cer_sum += lev(&o, &s) as f64 / s.len().max(1) as f64;
            box_ok &= same_box(ob, sb, tol);
        }
    }
    for (id, sb) in &shipped.blocks {
        box_ok &= ours.blocks.get(id).is_none_or(|ob| same_box(ob, sb, tol));
    }
    let miss = |a: &Page, b: &Page| b.lines.keys().filter(|k| !a.lines.contains_key(*k)).count();
    PageResult {
        ids_ok: ours.blocks.keys().eq(shipped.blocks.keys())
            && ours.lines.keys().eq(shipped.lines.keys()),
        box_ok,
        missing: miss(ours, shipped),
        extra: miss(shipped, ours),
        matched,
        cer_sum,
    }
}

fn main() -> Res<()> {
    let a = Args::parse();
    let (ours, mut shipped) = (load(&a.ours)?, load(&a.shipped)?);
    if a.subset {
        shipped.retain(|p, _| ours.contains_key(p));
    }
    let only_ours = ours.keys().filter(|p| !shipped.contains_key(*p)).count();
    let only_shipped = shipped.keys().filter(|p| !ours.contains_key(*p)).count();
    println!(
        "{:<70} {:>5} {:>5} {:>5} {:>5} {:>7}",
        "page", "ids", "bbox", "miss", "extra", "cer"
    );
    let (mut all_ok, mut pages, mut matched, mut cer_sum) = (true, 0, 0, 0.0);
    for (p, o) in &ours {
        let Some(s) = shipped.get(p) else { continue };
        let r = compare_page(&parse(o)?, &parse(s)?, a.tol);
        println!(
            "{:<70} {:>5} {:>5} {:>5} {:>5} {:>7.4}",
            &p[p.len().saturating_sub(68)..],
            if r.ids_ok { "ok" } else { "DIFF" },
            if r.box_ok { "ok" } else { "DIFF" },
            r.missing,
            r.extra,
            r.cer_sum / r.matched.max(1) as f64
        );
        all_ok &= r.ids_ok && r.box_ok;
        (pages, matched, cer_sum) = (pages + 1, matched + r.matched, cer_sum + r.cer_sum);
    }
    let cer = cer_sum / matched.max(1) as f64;
    println!(
        "pages compared {pages}, only ours {only_ours}, only shipped {only_shipped}, matched lines {matched}, mean line CER {cer:.4} (limit {})",
        a.max_cer
    );
    let ok = pages > 0 && only_ours == 0 && only_shipped == 0 && all_ok && cer <= a.max_cer;
    println!("RESULT {}", if ok { "OK" } else { "FAIL" });
    std::process::exit(i32::from(!ok));
}
