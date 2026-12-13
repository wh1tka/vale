// Original vector landscape. The two palettes share geometry so the horizon
// stays registered throughout the circular wipe, including during resizing.
pub fn landscape() -> String {
    use std::fmt::Write;
    let mut svg = String::from(
        r##"<svg viewBox="0 0 1100 680" preserveAspectRatio="xMidYMid slice" xmlns="http://www.w3.org/2000/svg"><defs>
    <linearGradient id="sky" x2="0" y2="1"><stop stop-color="var(--zenith)"/><stop offset=".55" stop-color="var(--haze)"/></linearGradient>
    <linearGradient id="lake" x2="0" y2="1"><stop stop-color="var(--water)"/><stop offset="1" stop-color="var(--deep)"/></linearGradient>
    <radialGradient id="glow"><stop stop-color="var(--sun)" stop-opacity=".58"/><stop offset="1" stop-color="var(--sun)" stop-opacity="0"/></radialGradient>
    <path id="fir" d="M0 0l-7 21 4-1-10 17 6-2-11 20 8-2-13 20 20-3v10h6V70l19 3-12-20 8 2L7 35l6 2L3 20l4 1Z"/>
    </defs><path fill="url(#sky)" d="M0 0h1100v680H0z"/><circle cx="742" cy="141" r="195" fill="url(#glow)"/><circle cx="742" cy="141" r="43" fill="var(--sun)"/>
    <g class="cloud" fill="white" opacity=".38"><path d="M75 107q52-5 83-15t85 1q42-2 78 14Z M259 123q71-11 143 0Z M822 167q71-26 159 0Z"/></g>
    <g class="stars" fill="#fffde1">"##,
    );
    for i in 1..100 {
        let _ = write!(
            svg,
            "<circle cx='{}' cy='{}' r='{}' opacity='.67'/>",
            i * 331 % 1100,
            i * i * 17 % 230,
            if i % 4 == 0 { 1.4 } else { 0.8 }
        );
    }
    svg.push_str(r##"</g><path fill="var(--far)" d="M0 216l91-26 82 36 80-17 57 22 58-25 32 6 96-64 43 36 19-7 90 61 34-19 39 10 80-48 51 14 103-75 145 82v211H0Z"/>
    <path fill="var(--snow)" opacity=".7" d="M418 200l78-52 43 36 19-7 47 32-62-17 6 11-43-27-9 13-12-8-36 16 11-12Z M895 171l70-51 77 43-60-16 10 16-31-17-20 15 3-10Z"/>
    <path fill="var(--ridge)" d="M0 126l115 57 29-8 90 55 37-7 98 45 43-9 59 23 73-7 85 30 71-25 35 3 91-56 39 1 116-65 119 14v234H0Z"/>
    <path fill="url(#lake)" d="M0 342h1100v338H0z"/>"##);
    for i in 0..75 {
        let _ = write!(
            svg,
            "<rect x='{}' y='{}' width='{}' height='1.6' rx='1' fill='var(--snow)' opacity='.27'/>",
            i * 153 % 1079,
            350 + i * i * 11 % 306,
            12 + i * 29 % 92
        );
    }
    for (n, color) in ["mist", "hill", "pine", "front"].iter().enumerate() {
        let _ = write!(svg, "<g fill='var(--{color})'>");
        let (left, right, base, spread) = match n {
            0 => (504, 595, 356, 128),
            1 => (416, 723, 421, 130),
            2 => (355, 793, 536, 202),
            _ => (490, 651, 708, 216),
        };
        for (start, end) in [(0, left), (right, 1100)] {
            let y = |x: i32| {
                let t = if start == 0 {
                    (end - x) as f64 / end as f64
                } else {
                    (x - start) as f64 / (end - start) as f64
                };
                (base as f64 - spread as f64 * t.powf(1.3)
                    + 9. * (x as f64 * 0.021).sin()
                    + 4. * (x as f64 * 0.057).sin()) as i32
            };
            let _ = write!(svg, "<path d='M{start} {base}");
            for x in (start..=end).step_by(4) {
                let _ = write!(svg, "L{x} {}", y(x));
            }
            let _ = write!(svg, "L{end} {base}Z'/>");
            for x in (start..end).step_by([3, 5, 9, 17][n]) {
                if n == 1 && (168..260).contains(&x) {
                    continue;
                }
                let scale = (0.3 + ((x * 31 + x * x * 19) % 101) as f64 / 100.)
                    * [0.18, 0.46, 0.86, 1.95][n];
                let _ = write!(
                    svg,
                    "<use href='#fir' transform='translate({x} {}) scale({scale:.3})'/>",
                    y(x) - (74. * scale) as i32
                );
            }
        }
        if n == 1 {
            svg.push_str(r##"<g transform="translate(213 355)"><path d="M-71 12Q-12-6 70 22v24h-141Z"/><path stroke="var(--snow)" opacity=".53" fill="none" stroke-width="3" stroke-linecap="round" d="M12-36q8-9-4-17t0-16"/><path fill="var(--pine)" d="M9-37h7v21H9zM-24-15h48V9h-48Z"/><path fill="var(--cabin)" d="M-23-16l13-14L4-16V6h-27Z"/><path fill="var(--front)" d="M-30-14l19-20h23l18 20H2L-11-28l-13 14Z"/><path fill="var(--lamp)" d="M-15-11h8v9h-8zM9-9h9v6H9z"/></g>"##);
        }
        svg.push_str("</g>");
    }
    svg + "</svg>"
}
