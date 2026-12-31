// Small cached RGB banners drawn in dashboard coordinates.
use super::mix;
pub const W: i32 = 480;
pub const H: i32 = 72;
pub fn banner(id: usize, p: &[u32; 56]) -> Vec<u32> {
    let mut data = Vec::with_capacity((W * H) as usize);
    let (a, b) = (p[8], p[9]);
    for y in 0..H {
        for x in 0..W {
            let u = x - 240;
            let v = y - 36;
            let r = u * u + v * v;
            let seed = |i: i32, j: i32| {
                ((i as u32).wrapping_mul(2654435761) ^ (j as u32).wrapping_mul(805459861))
                    .wrapping_mul(7919)
                    % 997
            };
            let noise = seed(x, y);
            let mut c = mix(p[0], p[1], y as f64 / 72.);
            let ridge = |period: i32| (x % period - period / 2).abs();
            let stars = if noise < 6 { p[6] } else { c };
            let wave = |s: f64| (x as f64 / s).sin() * 6.;
            c = match id {
                0 => {
                    if (u * u + v * v * 21 - 1880).abs() < 270 && (v > 0 || r > 625) {
                        a
                    } else if r < 625 {
                        mix(a, b, (v + 25) as f64 / 50.)
                    } else {
                        stars
                    }
                }
                1 => {
                    if y > 12 + seed(x / 17, 0) as i32 % 51 {
                        if x % 17 < 2 {
                            a
                        } else if x % 6 < 3 && y % 7 < 2 {
                            b
                        } else {
                            p[0]
                        }
                    } else {
                        stars
                    }
                }
                2 => {
                    if (x % 50 - 25).abs() < 3 || ((x % 50 - 25).abs() + y % 17 < 19 && y < 52) {
                        mix(c, a, if x % 50 < 25 { 0.22 } else { 0.48 })
                    } else {
                        c
                    }
                }
                3 => {
                    if ((u.abs() - 32).pow(2) + v * v * 7 < 200) && (u.abs() - 32).abs() > 2 {
                        a
                    } else if y > 52 && noise < 90 {
                        b
                    } else {
                        c
                    }
                }
                4 => {
                    if r.abs_diff(400) < 24 || r.abs_diff(900) < 38 || x % 60 == 0 || v == 0 {
                        a
                    } else if r < 900 && v <= 0 && u >= -v {
                        mix(c, a, 0.5)
                    } else {
                        c
                    }
                }
                5 => {
                    if (y - 45 - wave(17.) as i32).rem_euclid(12) < 2 && y > 24 {
                        a
                    } else if ((x % 48 - 20).pow(2) + (y - 12 - (x / 48) % 4 * 7).pow(2) - 25).abs()
                        < 8
                    {
                        b
                    } else {
                        c
                    }
                }
                6 => {
                    if (y == 18 || y == 19 || y == 26 || y == 27) && u.abs() < 46
                        || (u.abs() - 29).abs() < 3 && y > 19
                    {
                        p[0]
                    } else if r < 960 {
                        b
                    } else if noise < 24 {
                        a
                    } else {
                        c
                    }
                }
                7 => {
                    if y > 42 || ridge(72) < 14 && y > 15 && (y > 21 || x % 9 < 5) {
                        if y % 10 == 0 || (x + y / 10 * 12) % 24 == 0 {
                            p[0]
                        } else {
                            mix(c, a, 0.4)
                        }
                    } else {
                        stars
                    }
                }
                8 => {
                    let d = x % 64 - 32;
                    let rr = d * d + v * v;
                    if rr < 64
                        || (rr > 237
                            && rr
                                < if ((v as f64).atan2(d as f64) * 12.).cos() > 0. {
                                    760
                                } else {
                                    550
                                })
                    {
                        if x / 64 % 2 == 0 {
                            a
                        } else {
                            b
                        }
                    } else {
                        c
                    }
                }
                9 => {
                    if y > ridge(91) + 6 {
                        if y < ridge(91) + 18 {
                            p[6]
                        } else if x % 91 < 45 {
                            b
                        } else {
                            a
                        }
                    } else {
                        c
                    }
                }
                10 => {
                    if y > 53 + (wave(9.) + wave(3.) + wave(5.)) as i32 - (ridge(41) * 2) {
                        mix(a, b, y as f64 / 72.)
                    } else if noise < 12 {
                        a
                    } else {
                        c
                    }
                }
                11 => {
                    let row = [0, 68, 40, 124, 214, 254, 170, 68, 0][y as usize / 8];
                    if (row >> (x % 80 / 8)) & 1 == 1 {
                        if x / 80 % 2 == 0 {
                            a
                        } else {
                            b
                        }
                    } else {
                        c
                    }
                }
                12 => {
                    let k = (y + seed(x / 9, 7) as i32) % 71;
                    if x % 9 < 6
                        && y % 9 < 7
                        && (x % 9 == 0
                            || x % 9 == 5
                            || y % 9 == 0
                            || y % 9 == 6
                            || seed(x / 9, y / 9) % 3 == 0)
                    {
                        mix(c, a, k as f64 / 71.)
                    } else {
                        c
                    }
                }
                13 => {
                    if (x + y) % 38 < 17 && (y - 36).abs() < 13 && noise > 140 {
                        a
                    } else if noise < 80 {
                        mix(c, b, 0.4)
                    } else {
                        c
                    }
                }
                14 => {
                    if (x + y) % 63 < 2 || (x - y).rem_euclid(63) < 2 {
                        a
                    } else if (x as f64 / 23. + wave(12.) / 3. + y as f64 / 11.).sin() > 0.97 {
                        mix(c, b, 0.32)
                    } else {
                        c
                    }
                }
                15 => {
                    if ridge(49) < 2
                        || (ridge(49) - (y - 13).rem_euclid(32) / 2).abs() < 2 && y > 13 && y < 59
                    {
                        a
                    } else {
                        c
                    }
                }
                16 => {
                    if y > 55 || ridge(110) < 19 && y > 18 + x % 4 || ridge(110) < 26 && y > 42 {
                        mix(c, b, 0.64)
                    } else if r < 808 {
                        a
                    } else {
                        c
                    }
                }
                17 => {
                    if ridge(41) < (y - 9) / 3 && y < 65 {
                        mix(c, a, 0.62)
                    } else if ridge(67) < (y - 17) / 2 {
                        mix(c, b, 0.35)
                    } else {
                        stars
                    }
                }
                18 => {
                    if r.abs_diff(720) < 38 || r < 28 || v.abs() < 2 && u.abs() < 60 || u.abs() < 2
                    {
                        a
                    } else if y % 6 == 0 {
                        mix(c, b, 0.22)
                    } else {
                        c
                    }
                }
                19 => {
                    if y > ridge(112) + 10 {
                        if x % 112 > 56 {
                            mix(c, a, 0.52)
                        } else {
                            a
                        }
                    } else if r < 633 {
                        b
                    } else {
                        c
                    }
                }
                20 => {
                    if u.abs() < 64 && (x / 12 + y / 12) % 2 == 0 {
                        p[6]
                    } else if u.abs() > 80 && (x + y / 2) % 52 < 12 {
                        a
                    } else {
                        c
                    }
                }
                21 => {
                    if v == 20 && u.abs() < 44
                        || v > 20 && v + u.abs() < 64
                        || u.abs() < 2
                        || u.abs() < (v + 30) / 2 && v < 14 && u.abs() > 4
                    {
                        a
                    } else if (v - wave(9.) as i32).abs() == 21 {
                        b
                    } else {
                        c
                    }
                }
                22 => {
                    if ridge(54) * 2 + v.abs() < 31 {
                        if x % 54 < 27 {
                            a
                        } else {
                            b
                        }
                    } else {
                        stars
                    }
                }
                23 => {
                    if y < 7 + seed(x / 8, 9) as i32 % 45 / (1 + (x % 8 - 4).abs() / 2) {
                        a
                    } else {
                        c
                    }
                }
                _ => {
                    if y > 49 {
                        if y == 53 || y == 59 || y == 68 || (u * 40 / (y - 33)).rem_euclid(60) < 4 {
                            b
                        } else {
                            c
                        }
                    } else if r < 950 && (y < 26 || y % 5 < 3) {
                        a
                    } else {
                        stars
                    }
                }
            };
            data.push(mix(p[0], c, ((240 - u.abs()) as f64 / 46.).min(1.)));
        }
    }
    data
}
#[test]
fn unique_scenes() {
    let p = super::colors(&super::Theme::default());
    let all: std::collections::HashSet<_> = (0..25).map(|i| banner(i, &p)).collect();
    assert_eq!(all.len(), 25);
}
