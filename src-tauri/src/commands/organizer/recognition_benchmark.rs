//! Run directly with rustc --edition 2021 --test recognition_benchmark.rs
//! or as part of the application tests. Labels do not use the parser.
#[path = "normalize.rs"]
mod parser;
use parser::parse_release_name;
use std::collections::HashMap;

const FILMS: &[(&str, i64)] = &[
    ("1917", 2019), ("2012", 2009), ("1984", 1984),
    ("2001 A Space Odyssey", 1968), ("Blade Runner 2049", 2017),
    ("The Number 23", 2007), ("300", 2006), ("9", 2009),
    ("12 Angry Men", 1957), ("8 Mile", 2002), ("District 9", 2009),
    ("John Wick Chapter 4", 2023), ("Dune Part Two", 2024),
    ("Dune", 1984), ("Dune", 2021), ("It", 2017), ("It", 1990),
    ("The Thing", 1982), ("The Thing", 2011), ("Up", 2009),
    ("A Quiet Place Part II", 2021), ("Apollo 13", 1995), ("Se7en", 1995),
    ("Ocean's Eleven", 2001), ("Fargo", 1996), ("Tenet", 2020),
    ("The Office", 2015), ("The Matrix", 1999), ("The General", 1926),
    ("The Batman", 2022), ("King Kong", 1933), ("King Kong", 2005),
    ("جدایی نادر از سیمین", 2011), ("درباره الی", 2009), ("فروشنده", 2016),
    ("خانه دوست کجاست", 1987), ("ابد و یک روز", 2016), ("متری شیش و نیم", 2019),
    ("طعم گیلاس Taste of Cherry", 1997), ("شهر زیبا", 2004),
];
const SHOWS: &[&str] = &[
    "Breaking Bad", "The Office US", "The Office UK", "Fargo", "Dark",
    "Better Call Saul", "Mr Robot", "The 100", "24", "1899", "Lost",
    "Star Trek Voyager", "One Piece", "Attack on Titan", "Arcane", "Planet Earth II",
    "شهرزاد", "پوست شیر", "قورباغه", "پایتخت", "یاغی", "مختارنامه",
    "گربه سیاه Black Cat", "شهر خاموش", "خانه سبز", "راه شب",
];
#[derive(Debug)]
struct Case {
    name: String, title: &'static str, year: Option<i64>, season: Option<i64>, episode: Option<i64>,
}
fn cases() -> Vec<Case> {
    let mut cases = vec![];
    for &(title, y) in FILMS {
        let dots = title.replace(' ', ".");
        for name in [
            format!("{dots}.{y}.1080p.BluRay.x265.mkv"),
            format!("[YTS] {title} ({y}) 4K HEVC.mp4"),
            format!("{title} - {y} - Dual Audio WEB-DL.mkv"),
            format!("{dots}.{y}.Director's.Cut.REMUX.mkv"),
            format!("{title}_{y}_AV1_HDR10.mkv"),
            format!("دانلود فیلم {title} {y} دوبله فارسی.mkv"),
            format!("{dots}.{y}.CD2.720p.avi"),
            format!("{title} [{y}] 10bit Dolby Vision.mkv"),
        ] { cases.push(Case{name,title,year:Some(y),season:None,episode:None}); }
    }
    for &title in SHOWS {
        let dots = title.replace(' ', ".");
        let under = title.replace(' ', "_");
        for (marker, season, episode) in [
            ("S01E01",Some(1),1), ("S1E2",Some(1),2), ("S01.E03",Some(1),3),
            ("S01 E04",Some(1),4), ("S01-E05",Some(1),5),
            ("Season 01 Episode 06",Some(1),6), ("Season.1.Episode.7",Some(1),7),
            ("Season 1 - Episode 8",Some(1),8), ("1x09",Some(1),9),
            ("01x10",Some(1),10), ("EP11",None,11), ("E12",None,12),
            ("Episode 013",None,13), ("S02E01E02",Some(2),1), ("S02E03-E05",Some(2),3),
            ("S02E06-08",Some(2),6), ("S00E01",Some(0),1), ("Special 02",Some(0),2),
            ("OVA 03",Some(0),3), ("فصل اول قسمت اول",Some(1),1),
            ("فصل ۱ قسمت ۲",Some(1),2), ("فصل دوم قسمت دوازدهم",Some(2),12),
            ("فصل سوم قسمت ۲۱",Some(3),21), ("قسمت دوازدهم",None,12),
            ("قسمت ۱۲",None,12), ("قسمت بیست و سوم",None,23),
            ("S03E12",Some(3),12), ("Episode 124",None,124),
        ] {
            let name = match (title.len() + episode as usize) % 4 {
                0 => format!("{dots}.{marker}.720p.WEB-DL.mkv"),
                1 => format!("{title} - {marker} - 1080p.mp4"),
                2 => format!("{under}_{marker}_x265.mkv"),
                _ => format!("{title} {marker} [Dual Audio].mkv"),
            };
            cases.push(Case{name,title,year:None,season,episode:Some(episode)});
        }
    }
    cases
}

fn score(cases: &[Case]) {
    let mut correct = [0;5];
    let mut pairs = HashMap::new();
    let mut actual = HashMap::new();
    let mut expected = HashMap::new();
    let mut errors = 0;
    for case in cases {
        let p = parse_release_name(&case.name);
        let tv = p.episode.is_some() || p.season.is_some();
        let fields = [tv == case.episode.is_some(), p.title == case.title, p.year == case.year,
                      p.season == case.season, p.episode == case.episode];
        for (count, ok) in correct.iter_mut().zip(fields) { *count += usize::from(ok); }
        if !fields.iter().all(|v| *v) {
            errors += 1;
            if errors <= 15 { println!("{} -> {:?} {:?} {:?} {:?}",case.name,p.title,p.year,p.season,p.episode); }
        }
        let label = (case.title,case.year,case.episode.is_some());
        let guess = (p.title,p.year,tv);
        *expected.entry(label).or_insert(0usize) += 1;
        *actual.entry(guess.clone()).or_insert(0usize) += 1;
        *pairs.entry((label,guess)).or_insert(0usize) += 1;
    }
    let count = |n:&usize| n*(n-1)/2;
    let tp:usize = pairs.values().map(count).sum();
    let predicted:usize = actual.values().map(count).sum();
    let truth:usize = expected.values().map(count).sum();
    println!("n={} kind/title/year/season/episode={correct:?} errors={errors} predicted_pairs={predicted} true_pairs={truth} correct_pairs={tp} false_merges={} splits={}",cases.len(),predicted-tp,truth-tp);
    assert_eq!(errors,0);
    assert_eq!(predicted,truth);
    assert_eq!(tp,truth);
}
#[test]
fn labeled_releases() { score(&cases()); }

#[test]
fn synthetic_scale() {
    let data=cases();
    for n in [1000usize,10000,25000,50000,100000] {
        let start=std::time::Instant::now();
        let mut groups=HashMap::new();
        let mut physical=std::collections::HashSet::new();
        for i in 0..n {
            let case=&data[i%data.len()];
            let file=format!("drive{}/batch{}/{}",i%5,i,case.name);
            assert!(physical.insert(file));
            let p=parse_release_name(&case.name);
            *groups.entry((p.title,p.year,p.episode.is_some())).or_insert(0usize)+=1;
        }
        println!("virtual files={n} groups={} elapsed_ms={}",groups.len(),start.elapsed().as_millis());
        assert_eq!(physical.len(),n);
    }
}

#[test]
fn holdout() {
    let mut set = vec![];
    for (name,title,year) in [
        ("Class.of.1984.1982.1080p.mkv","Class of 1984",Some(1982)),
        ("2001.A.Space.Odyssey.mkv","2001 A Space Odyssey",None),
        ("The.Last.Duel.WEB-DL.mkv","The Last Duel",None),
        ("1917.1080p.BluRay.mkv","1917",None),
        ("Episode.Zero.2003.mkv","Episode Zero",Some(2003)),
        ("The.Original.Kings.of.Comedy.2000.mkv","The Original Kings of Comedy",Some(2000)),
        ("Blade.Runner.2049.2160p.mkv","Blade Runner 2049",None),
        ("فیلم من ۲۰۲۲ 1080p.mkv","فیلم من",Some(2022)),
        ("Chapter.27.2007.mkv","Chapter 27",Some(2007)),
    ] { set.push(Case{name:name.into(),title,year,season:None,episode:None}); }
    for (name,title,s,e) in [
        ("Beef.S1.E9.mkv","Beef",Some(1),9),
        ("شب.فصل.چهارم.قسمت.سی.و.دوم.mkv","شب",Some(4),32),
        ("The.Bear.S00E02.mkv","The Bear",Some(0),2),
        ("Cowboy Bebop - 026 [1080p].mkv","Cowboy Bebop",None,26),
    ] { set.push(Case{name:name.into(),title,season:s,episode:Some(e),year:None}); }
    score(&set);
}
