use std::time::Instant;

use super::*;
use crate::settings::{Control, PlayerStyle, Range};

/// MacBook Pro 14 inci.
const NOTCH: Size = Size::new(185.0, 32.0);
/// Layar yang sama dengan skala terkecil, jadi notch-nya paling lebar.
const WIDE: Size = Size::new(220.0, 38.0);
/// Layar tanpa notch.
const PLAIN: Size = Size::new(DEFAULT_NOTCH_WIDTH, MIN_NOTCH_HEIGHT);
const LYRICS: Block = Block {
    width: 400.0,
    height: 40.0,
};
const PLAYING: Body = Body::Player { playing: true };

/// Semua sisi sampul dan tinggi pemutar yang bisa dipilih, di pemutar yang paling sempit, yang di
/// antaranya, dan yang paling lebar.
fn player_sizes() -> impl Iterator<Item = Sizes> {
    let every = |(min, max, step): Range| {
        let steps = ((max - min) / step) as usize;
        (0..=steps).map(move |index| min + step * index as f64)
    };
    let widths = [PLAYER_WIDTHS.0, 501.0, PLAYER_WIDTHS.1];
    every(COVER_SIZES).step_by(3).flat_map(move |cover| {
        every(PLAYER_HEIGHTS)
            .step_by(2)
            .flat_map(move |height| widths.map(|width| Sizes::new(cover, Size::new(width, height))))
    })
}

/// Notch yang terbuka tanpa kalender dan cermin.
fn opened(notch: Size, body: Body, sizes: Sizes, lyrics: f64) -> Layout {
    let columns = Columns::new(notch, sizes, false, false);
    Layout::open(notch, body, columns, lyrics)
}

fn right(rect: Rect) -> f64 {
    rect.x + rect.width
}

fn bottom(rect: Rect) -> f64 {
    rect.y + rect.height
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < right(b) && b.x < right(a) && a.y < bottom(b) && b.y < bottom(a)
}

#[test]
fn notch_size_follows_the_screen() {
    assert_eq!(notch_size(1512.0, (663.0, 664.0), 32.0, 33.0), NOTCH);
    let external = notch_size(1920.0, (0.0, 0.0), 0.0, 30.0);
    assert_eq!(external, Size::new(DEFAULT_NOTCH_WIDTH, 30.0));
    let hidden_menu_bar = notch_size(1920.0, (0.0, 0.0), 0.0, 0.0);
    assert_eq!(hidden_menu_bar.height, MIN_NOTCH_HEIGHT);
}

#[test]
fn closed_height_follows_the_setting() {
    let height = |real, height| closed_size(NOTCH, real, 38.0, (height, 20.0)).height;
    assert_eq!(height(true, Height::Notch), 32.0);
    assert_eq!(height(true, Height::MenuBar), 38.0);
    assert_eq!(height(false, Height::Custom), 20.0);
    assert_eq!(height(false, Height::Notch), DEFAULT_NOTCH_HEIGHT);
}

#[test]
fn idle_notch_is_as_big_as_the_real_one() {
    let layout = Layout::closed(NOTCH, Sides::Empty, Below::Nothing);
    assert_eq!(layout.width - 2.0 * CLOSED_RADII.0, NOTCH.width);
    assert_eq!(layout.height, NOTCH.height);
}

#[test]
fn closed_content_is_beside_the_real_notch() {
    for notch in [NOTCH, PLAIN] {
        for below in [Below::Nothing, Below::Lyrics(LYRICS), Below::Row] {
            let layout = Layout::closed(notch, Sides::Song, below);
            assert!(right(layout.art) < -notch.width / 2.0);
            assert!(layout.bars.x > notch.width / 2.0);
            assert!(right(layout.bars) < layout.width / 2.0 - CLOSED_RADII.0);
            assert!(bottom(layout.art) < notch.height);
        }
    }
}

#[test]
fn closed_lyrics_are_below_the_real_notch() {
    let layout = Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS));
    assert!(layout.lyrics.y >= NOTCH.height);
    assert!(bottom(layout.lyrics) < layout.height);
    assert!(right(layout.lyrics) < layout.width / 2.0 - CLOSED_RADII.0);
    assert!(!overlap(layout.art, layout.lyrics) && !overlap(layout.bars, layout.lyrics));
    // Notch-nya hanya melebar secukupnya.
    assert_eq!(closed_lyrics_width(100.0), CLOSED_LYRICS_WIDTHS.0);
    assert_eq!(closed_lyrics_width(401.5), 402.0);
    assert_eq!(closed_lyrics_width(900.0), CLOSED_LYRICS_WIDTHS.1);
}

#[test]
fn lyrics_beside_the_notch_do_not_overlap_anything() {
    for notch in [NOTCH, PLAIN] {
        for song in [true, false] {
            for (width, height) in [(120.0, 20.0), (280.0, 60.0)] {
                let lane = Lane {
                    width,
                    height,
                    song,
                };
                for below in [Below::Nothing, Below::Row] {
                    let layout = Layout::closed(notch, Sides::Lyrics(lane), below);
                    assert!(right(layout.lyrics) < -notch.width / 2.0);
                    assert!(layout.next.x > notch.width / 2.0);
                    for part in [layout.lyrics, layout.next] {
                        assert!(part.y >= 0.0 && bottom(part) <= layout.strip);
                        assert!(-part.x < layout.width / 2.0 - CLOSED_RADII.0);
                        assert!(right(part) < layout.width / 2.0 - CLOSED_RADII.0);
                        if below == Below::Row {
                            assert!(!overlap(part, layout.row()));
                        }
                    }
                    if song {
                        assert!(right(layout.art) < layout.lyrics.x);
                        assert!(right(layout.next) < layout.bars.x);
                    }
                    assert!(layout.hover_area().contains(Point::new(layout.next.x, 5.0)));
                }
            }
        }
    }
    let widest = Lane {
        width: lane_width(9_999.0, widest_lane(NOTCH, true, None)),
        height: 60.0,
        song: true,
    };
    let layout = Layout::closed(NOTCH, Sides::Lyrics(widest), Below::Nothing);
    assert!(window_size(NOTCH, 100.0).width > layout.width);
}

#[test]
fn lyrics_beside_the_notch_leave_the_menu_icon_clickable() {
    for song in [true, false] {
        for icon in [300.0, 381.0, 420.0, 900.0] {
            let width = lane_width(9_999.0, widest_lane(NOTCH, song, Some(icon)));
            let lane = Lane {
                width,
                height: 40.0,
                song,
            };
            let layout = Layout::closed(NOTCH, Sides::Lyrics(lane), Below::Nothing);
            assert!(layout.width / 2.0 < icon, "ikon di {icon} tertutup");
        }
        assert_eq!(widest_lane(NOTCH, song, Some(900.0)), LANE_WIDTHS.1);
        // Ikon yang menempel di notch tidak membuat liriknya hilang.
        assert_eq!(widest_lane(NOTCH, song, Some(100.0)), LANE_WIDTHS.0);
    }
}

#[test]
fn open_content_is_inside_and_does_not_overlap() {
    let notches = [NOTCH, WIDE, PLAIN];
    for (notch, size) in notches
        .into_iter()
        .flat_map(|notch| player_sizes().map(move |size| (notch, size)))
    {
        let player = Columns::new(notch, size, false, false).parts();
        let layout = opened(notch, PLAYING, size, 60.0);
        assert_eq!(player.art, layout.art);
        assert_eq!(player.art.width, size.cover);
        assert_eq!(player.beside.height, size.player.height);
        let mut parts = vec![
            player.art,
            player.title,
            player.artist,
            player.scrubber,
            player.elapsed,
            player.total,
            Rect {
                height: 60.0,
                ..layout.note()
            },
        ];
        let sizes = [30.0, 30.0, 40.0, 30.0].map(|side| Size::new(side, side));
        let [a, b, c, d] = sizes;
        let slots = player.slots([a, b, c, d, OPEN_VOLUME]);
        let (volume, slider) = split_volume(slots[4]);
        parts.extend(slots[..4].iter().copied().chain([volume, slider]));
        for (index, &part) in parts.iter().enumerate() {
            assert!(part.y > notch.height, "{part:?} tertutup notch asli");
            assert!(bottom(part) < layout.height);
            assert!(right(part) <= layout.width / 2.0 - OPEN_PADDING);
            assert!(-part.x <= layout.width / 2.0 - OPEN_PADDING);
            for &other in &parts[index + 1..] {
                assert!(!overlap(part, other), "{part:?} dan {other:?}");
            }
        }
        // Tab, tombol pengaturan, dan baterai berada di samping notch asli.
        let header = Header::new(notch);
        assert!(right(header.tabs[1]) < -notch.width / 2.0);
        assert!(-header.tabs[0].x <= layout.width / 2.0 - OPEN_PADDING);
        for header in [header, header.with(false, true, true)] {
            assert!(header.gear.x > notch.width / 2.0);
            assert!(header.mirror.x > notch.width / 2.0);
            assert!(!overlap(header.gear, header.mirror));
            assert!(!overlap(header.mirror, header.refetch));
            assert!(header.refetch.x > notch.width / 2.0);
            assert!(bottom(header.gear) < player.title.y);
            assert!(right(header.gear) <= layout.width / 2.0 - OPEN_PADDING);
        }
        assert!(!overlap(header.gear, header.battery));
        assert_eq!(header.with(true, false, true).mirror, header.gear);
        assert_eq!(header.with(true, false, true).refetch, header.mirror);
        assert_eq!(header.with(true, true, false).refetch, header.mirror);
        assert_eq!(header.with(true, false, false).refetch, header.gear);
        assert_eq!(right(header.battery), layout.width / 2.0 - OPEN_PADDING);
    }
}

#[test]
fn only_the_player_follows_its_size() {
    let largest = opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0);
    for size in player_sizes() {
        let shelf = opened(NOTCH, Body::Shelf, size, 0.0);
        assert_eq!(shelf.height, 190.0);
        let layout = opened(NOTCH, PLAYING, size, 60.0);
        // Sampulnya tidak ikut membesar saat rak file dibuka.
        assert_eq!(shelf.art, layout.art);
        // Liriknya naik setinggi yang dikurangi dari sampul dan pemutarnya.
        for (now, before) in [
            (layout.height, largest.height),
            (layout.lyrics.y, largest.lyrics.y),
        ] {
            assert_eq!(before - now, BODY_HEIGHT - size.height());
        }
        // Di samping kalender atau cermin, pemutarnya setinggi keduanya.
        for (calendar, mirror) in [(true, false), (false, true), (true, true)] {
            let columns = Columns::new(NOTCH, size, calendar, mirror);
            assert_eq!(
                columns,
                Columns::new(NOTCH, Sizes::LARGEST, calendar, mirror)
            );
        }
    }
}

#[test]
fn a_small_player_still_has_every_button() {
    use crate::settings::Control::*;
    let chosen = [Shuffle, Previous, PlayPause, Next, Volume];
    for size in player_sizes() {
        let player = Columns::new(NOTCH, size, false, false).parts();
        for volume_open in [false, true] {
            let (shown, places) = player.controls(chosen, volume_open);
            assert_eq!(shown, chosen);
            for place in places {
                assert!(!overlap(place, player.title) && !overlap(place, player.scrubber));
                assert!(place.y >= player.beside.y);
                assert!(bottom(place) <= bottom(player.beside));
                assert!(place.x >= player.beside.x && right(place) <= right(player.beside));
            }
        }
        assert!(player.title.width > 85.0, "judulnya tetap terbaca");
    }
}

#[test]
fn cover_and_player_have_their_own_size() {
    let parts = |cover, width, height| {
        let sizes = Sizes::new(cover, Size::new(width, height));
        let columns = Columns::new(NOTCH, sizes, false, false);
        (columns.player, columns.parts())
    };
    for (cover, width, height) in [
        (32.0, 578.0, 138.0),
        (128.0, 578.0, 54.0),
        (66.0, 430.0, 76.0),
        (41.0, 501.0, 97.0),
    ] {
        let (column, player) = parts(cover, width, height);
        let Player { art, beside, .. } = player;
        assert_eq!((art.width, art.height), (cover, cover));
        assert_eq!(beside.height, height);
        // Keduanya sejajar di tengah, dan pemutarnya di tengah notch.
        let middle = |rect: Rect| rect.y + rect.height / 2.0;
        assert!((middle(art) - middle(column)).abs() <= 0.5);
        assert!((middle(beside) - middle(column)).abs() <= 0.5);
        let (left, edge) = (art.x - ART_INSET, right(beside));
        assert_eq!(edge - left, width);
        assert!((edge + left).abs() <= 1.0);
        // Tepi sampulnya tepat di batas poin, jadi tetap tajam.
        assert_eq!((art.x.fract(), art.y.fract()), (0.0, 0.0));
    }
    // Di samping sampul yang besar, pemutar yang sempit melebar sampai tombolnya muat.
    let (_, wide) = parts(128.0, 430.0, 138.0);
    assert_eq!(wide.beside.width, MIN_CONTROLS);
}

/// Isi notch yang terbuka di tema pemutar yang lain, dengan sampul terkecil sampai terbesar.
fn styled(style: Option<PlayerStyle>) -> impl Iterator<Item = Columns> {
    player_sizes().step_by(5).map(move |sizes| {
        let sizes = sizes.with_style(style);
        Columns::new(NOTCH, sizes, false, false)
    })
}

#[test]
fn a_player_of_only_buttons_is_one_low_row() {
    use crate::settings::Control::*;
    let chosen = [Shuffle, Previous, PlayPause, Next, Volume];
    for columns in styled(Some(PlayerStyle::Buttons)) {
        let player = columns.parts();
        assert!(!player.has_titles() && player.art.width == 0.0);
        let layout = Layout::open(NOTCH, PLAYING, columns, 60.0);
        assert_eq!(layout.art_opacity, 0.0, "sampulnya tidak tampil");
        for volume_open in [false, true] {
            let (shown, places) = player.controls(chosen, volume_open);
            assert_eq!(shown, chosen);
            for (index, place) in places.into_iter().enumerate() {
                assert!(place.y > NOTCH.height && bottom(place) < layout.lyrics.y);
                assert!(places[..index].iter().all(|&other| !overlap(place, other)));
            }
            let middle = (places[0].x + right(places[4])) / 2.0;
            assert!(middle.abs() <= 1.0, "di tengah notch");
        }
        let full = opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0);
        assert!(layout.lyrics.y < full.lyrics.y && layout.height < full.height);
    }
}

#[test]
fn lyrics_fit_between_the_cover_and_the_buttons() {
    use crate::settings::Control::*;
    let chosen = [Shuffle, Previous, PlayPause, Next, Volume];
    for (columns, lyrics) in
        styled(Some(PlayerStyle::Around)).flat_map(|columns| [30.0, 240.0].map(|it| (columns, it)))
    {
        let player = columns.parts();
        let layout = Layout::open(NOTCH, PLAYING, columns, lyrics);
        assert_eq!(layout.art, player.art);
        assert_eq!(layout.art_opacity, 1.0);
        assert_eq!(layout.lyrics.width, columns.lyrics_width());
        assert!(layout.lyrics.width >= 280.0, "liriknya tetap terbaca");
        for volume_open in [false, true] {
            let (shown, places) = player.controls(chosen, volume_open);
            assert_eq!(shown, chosen);
            let parts = [&places[..], &[player.art, layout.lyrics]].concat();
            for (index, &part) in parts.iter().enumerate() {
                assert!(part.y > NOTCH.height && bottom(part) < layout.height);
                assert!(right(part).max(-part.x) <= layout.width / 2.0 - OPEN_PADDING);
                assert!(parts[..index].iter().all(|&other| !overlap(part, other)));
            }
        }
        // Yang lebih pendek berada di tengah yang lebih tinggi.
        let middle = |rect: Rect| rect.y + rect.height / 2.0;
        if lyrics < columns.player.height {
            assert!((middle(layout.lyrics) - middle(player.art)).abs() <= 1.0);
        } else {
            assert_eq!(layout.lyrics.y, columns.player.y);
        }
    }
}

#[test]
fn an_open_volume_slider_keeps_the_play_button_beside_it() {
    use crate::settings::Control::*;
    let sizes = Sizes::LARGEST.with_style(Some(PlayerStyle::Around));
    let player = Columns::new(NOTCH, sizes, false, false).parts();
    for (chosen, left) in [
        (
            [Empty, Volume, PlayPause, Next, Empty],
            [Empty, Volume, PlayPause, Empty, Empty],
        ),
        (
            [Empty, Previous, PlayPause, Volume, Empty],
            [Empty, Empty, PlayPause, Volume, Empty],
        ),
        ([Volume; 5], [Volume, Volume, Empty, Empty, Empty]),
    ] {
        assert_eq!(player.controls(chosen, false).0, chosen);
        let (shown, places) = player.controls(chosen, true);
        assert_eq!(shown, left);
        for (control, place) in shown.into_iter().zip(places) {
            let fits = place.x >= player.beside.x && right(place) <= right(player.beside);
            assert!(control == Empty || fits, "{control:?}");
        }
    }
}

#[test]
fn lyrics_take_the_place_of_a_hidden_player() {
    let body = Header::new(NOTCH).body;
    for columns in styled(None) {
        let layout = Layout::open(NOTCH, PLAYING, columns, 60.0);
        assert_eq!(layout.art_opacity, 0.0);
        assert_eq!((layout.lyrics.y, layout.lyrics.width), (body.y, body.width));
        assert_eq!(layout.height, bottom(layout.lyrics) + BOTTOM_PADDING);
    }
    // Di samping kalender atau cermin, liriknya di kolom pemutarnya.
    for (calendar, mirror) in [(true, false), (false, true), (true, true)] {
        let sizes = Sizes::LARGEST.with_style(None);
        let columns = Columns::new(NOTCH, sizes, calendar, mirror);
        for lyrics in [30.0, 240.0] {
            let layout = Layout::open(NOTCH, PLAYING, columns, lyrics);
            let place = layout.lyrics;
            assert_eq!(place.width, columns.lyrics_width());
            assert_eq!(
                (place.x, place.width),
                (columns.player.x, columns.player.width)
            );
            assert!(place.y >= body.y && bottom(place) < layout.height);
            assert!(layout.height > bottom(body));
        }
        // Di sana tidak ada tempat untuk lirik yang diapit.
        let sizes = Sizes::LARGEST.with_style(Some(PlayerStyle::Around));
        let columns = Columns::new(NOTCH, sizes, calendar, mirror);
        assert!(columns.parts().has_titles());
        assert_eq!(columns.lyrics_width(), OPEN_LYRICS_WIDTH);
    }
}

#[test]
fn lyrics_inside_the_closed_notch_are_between_the_cover_and_the_bars() {
    for (notch, song) in [(PLAIN, true), (PLAIN, false), (WIDE, true)] {
        let widest = widest_inside(notch, 0.0, song, None);
        let still = if song { Sides::Song } else { Sides::Empty };
        let still = Layout::closed(notch, still, Below::Nothing);
        for (text, height) in [(0.0, 20.0), (300.0, 20.0), (900.0, 90.0)] {
            let lane = Lane {
                width: inside_width(notch, text, widest),
                height,
                song,
            };
            let layout = Layout::closed(notch, Sides::Inside(lane), Below::Nothing);
            assert!(layout.width >= still.width, "notch-nya tidak menyempit");
            assert!(layout.has_closed_lyrics() && !still.has_closed_lyrics());
            assert_eq!(
                (layout.lyrics.width, layout.lyrics.height),
                (lane.width, height)
            );
            assert_eq!(layout.lyrics.x, -right(layout.lyrics));
            assert!(layout.lyrics.y >= LANE_PADDING);
            assert!(bottom(layout.lyrics) + LANE_PADDING <= layout.height);
            assert!(layout.hover_area().contains(Point::new(0.0, 0.0)));
            if song {
                let side = layout.art.width;
                assert!(side >= still.art.width && side <= INSIDE_COVER.max(still.art.width));
                assert!(layout.art.y >= LANE_PADDING && bottom(layout.art) < layout.height);
                assert!(right(layout.art) < layout.lyrics.x);
                assert!(right(layout.lyrics) < layout.bars.x);
                assert_eq!(layout.bars.width, still.bars.width);
                assert_eq!(layout.art_opacity, 1.0);
                let middle = |rect: Rect| rect.x + rect.width / 2.0;
                assert_eq!(middle(layout.art), -middle(layout.bars), "sama jauhnya");
                let pads = layout.pads(notch);
                for (pad, object) in pads.into_iter().flatten().zip([layout.art, layout.bars]) {
                    assert_eq!(pad, object.grown(PAD_MARGIN));
                }
            }
        }
    }
}

#[test]
fn lyrics_inside_the_notch_leave_room_for_menu_bar_icons() {
    for (song, height) in [(true, 20.0), (false, 20.0), (true, 90.0)] {
        for icon in [200.0, 260.0, 301.0] {
            let lane = Lane {
                width: widest_inside(PLAIN, height, song, Some(icon)),
                height,
                song,
            };
            let layout = Layout::closed(PLAIN, Sides::Inside(lane), Below::Nothing);
            assert!(layout.width / 2.0 < icon, "ikon di {icon} tertutup");
        }
        let widest = |icon| widest_inside(PLAIN, height, song, icon);
        assert_eq!(widest(Some(900.0)), CLOSED_LYRICS_WIDTH);
        assert_eq!(widest(None), CLOSED_LYRICS_WIDTH);
        // Ikon yang menempel di notch tidak membuat liriknya hilang.
        assert_eq!(widest(Some(50.0)), inside_width(PLAIN, 0.0, 900.0));
    }
}

#[test]
fn an_empty_rect_has_no_points() {
    assert!(!Rect::default().contains(Point::ZERO));
    assert!(Rect::new(0.0, 0.0, 1.0, 1.0).contains(Point::ZERO));
}

#[test]
fn small_covers_have_smaller_corners() {
    let radius = |cover| {
        let sizes = Sizes::new(cover, Sizes::LARGEST.player);
        opened(NOTCH, PLAYING, sizes, 0.0).art_radius()
    };
    assert_eq!(radius(128.0), 13.0);
    assert_eq!(radius(66.0), 13.0);
    assert_eq!(radius(32.0), 8.0);
    let closed = Layout::closed(NOTCH, Sides::Song, Below::Nothing);
    assert_eq!(closed.art_radius(), 4.0);
}

#[test]
fn the_middle_of_the_notch_stays_empty_between_the_pads() {
    let inside = |outer: Rect, inner: Rect| {
        outer.x <= inner.x
            && outer.y <= inner.y
            && right(inner) <= right(outer)
            && bottom(inner) <= bottom(outer)
    };
    for notch in [NOTCH, WIDE, PLAIN] {
        let lane = Lane {
            width: 160.0,
            height: 20.0,
            song: true,
        };
        for (sides, below) in [
            (Sides::Song, Below::Nothing),
            (Sides::Song, Below::Lyrics(LYRICS)),
            (Sides::Title, Below::Nothing),
            (Sides::Lyrics(lane), Below::Nothing),
        ] {
            let layout = Layout::closed(notch, sides, below);
            let [Some(left), Some(other), None] = layout.pads(notch) else {
                panic!("{sides:?} berlatar di kiri dan kanan");
            };
            assert!(inside(left, layout.art) && inside(other, layout.bars));
            let middle = Rect::new(-notch.width / 2.0, 0.0, notch.width, layout.height);
            for pad in [left, other] {
                assert!(!overlap(pad, middle), "{sides:?}");
                assert!(!overlap(pad, layout.lyrics) && !overlap(pad, layout.next));
                assert!(pad.y >= 0.0 && bottom(pad) <= layout.strip);
            }
        }
        let face = Layout::closed(notch, Sides::Face, Below::Nothing);
        let [None, Some(behind), None] = face.pads(notch) else {
            panic!("hanya wajahnya yang berlatar");
        };
        assert!(inside(behind, face.bars));
        for (sides, objects) in [
            (Sides::Notice, notice_sides(notch)),
            (Sides::Hud, hud_sides(notch)),
        ] {
            let layout = Layout::closed(notch, sides, Below::Nothing);
            let [Some(left), Some(other), None] = layout.pads(notch) else {
                panic!("{sides:?} berlatar di kiri dan kanan");
            };
            for (pad, object) in [left, other].into_iter().zip(objects) {
                assert!(pad.x < object.x && right(pad) > right(object));
                assert!(pad.x.abs().min(right(pad).abs()) > notch.width / 2.0);
            }
        }
        let empty = Layout::closed(notch, Sides::Empty, Below::Nothing);
        assert_eq!(empty.pads(notch), [None; 3]);
        let row = Layout::closed(notch, Sides::Empty, Below::Row);
        let [None, None, Some(behind)] = row.pads(notch) else {
            panic!("hanya barisnya yang berlatar");
        };
        assert!(inside(behind, row.row()));
        assert!(behind.y > notch.height && bottom(behind) < row.height);
        let open = opened(notch, PLAYING, Sizes::LARGEST, 60.0);
        assert_eq!(open.pads(notch), [None; 3], "isinya berlatar sendiri");
    }
}

#[test]
fn a_row_of_buttons_shares_one_pad() {
    assert_eq!(pad([]), None);
    let header = Header::new(NOTCH);
    let tabs = pad(header.tabs).expect("ada tabnya");
    let buttons = pad([header.refetch, header.battery]).expect("ada tombolnya");
    assert_eq!((tabs.y, tabs.height), (buttons.y, buttons.height));
    for (pad, parts) in [(tabs, header.tabs), (buttons, [header.mirror, header.gear])] {
        for part in parts {
            assert!(pad.x < part.x && right(pad) > right(part));
        }
    }
    assert!(right(tabs) < -NOTCH.width / 2.0 && buttons.x > NOTCH.width / 2.0);
}

#[test]
fn the_pad_of_the_player_touches_nothing_else() {
    for sizes in player_sizes().step_by(7) {
        let player = Columns::new(NOTCH, sizes, false, false).parts();
        let area = player.pad(player.controls([Control::Next; 5], false));
        for part in [
            player.title,
            player.artist,
            player.scrubber,
            player.elapsed,
            player.total,
        ] {
            assert!(area.x < part.x && right(part) < right(area), "{part:?}");
            assert!(area.y <= part.y && bottom(part) <= bottom(area), "{part:?}");
        }
        let header = pad(Header::new(NOTCH).tabs).expect("ada tabnya");
        assert!(!overlap(area, header) && !overlap(area, player.art));
        let open = opened(NOTCH, PLAYING, sizes, 60.0);
        assert!(!overlap(area, open.lyrics) && right(area) < open.width / 2.0);
    }
}

#[test]
fn the_pad_of_a_player_without_titles_hugs_its_buttons() {
    use crate::settings::Control::*;
    let inner = [Previous, PlayPause, Next];
    let [a, b, c] = inner;
    for style in [PlayerStyle::Buttons, PlayerStyle::Around] {
        for columns in styled(Some(style)) {
            let player = columns.parts();
            let (controls, places) = player.controls([Empty, a, b, c, Empty], false);
            let area = player.pad((controls, places));
            assert!((area.x - places[1].x + PAD_MARGIN).abs() < 1e-9);
            assert!((right(area) - right(places[3]) - PAD_MARGIN).abs() < 1e-9);
            assert!(!overlap(area, player.art));
            let layout = Layout::open(NOTCH, PLAYING, columns, 60.0);
            assert!(!overlap(area, layout.lyrics) && bottom(area) < layout.height);
        }
    }
}

#[test]
fn notice_is_beside_the_real_notch() {
    let layout = Layout::closed(NOTCH, Sides::Notice, Below::Nothing);
    assert_eq!(layout.art_opacity, 0.0);
    let [left, other] = notice_sides(NOTCH);
    assert!(right(left) < -NOTCH.width / 2.0 && other.x > NOTCH.width / 2.0);
    assert!(right(other) <= layout.width / 2.0 - CLOSED_RADII.0);
    assert_eq!(-left.x, right(other));
}

#[test]
fn hud_fits_everywhere_and_does_not_overlap() {
    for (sides, percentage) in [
        (Sides::Empty, false),
        (Sides::Empty, true),
        (Sides::Song, true),
    ] {
        let layout = Layout::closed(NOTCH, sides, Below::Row);
        let beside = Layout::closed(NOTCH, Sides::Hud, Below::Nothing);
        let open = opened(NOTCH, PLAYING, Sizes::LARGEST, 0.0);
        for (meter, layout) in [
            (Meter::below(layout.row(), percentage), layout),
            (Meter::beside(NOTCH, percentage), beside),
            (Meter::in_header(NOTCH, percentage), open),
        ] {
            let parts = [Some(meter.icon), meter.name, Some(meter.bar), meter.value];
            let parts: Vec<Rect> = parts.into_iter().flatten().collect();
            for (index, &part) in parts.iter().enumerate() {
                assert!(part.width > 0.0, "{part:?}");
                assert!(right(part) < layout.width / 2.0 && -part.x < layout.width / 2.0);
                assert!(part.y >= 0.0 && bottom(part) < layout.height);
                for &other in &parts[index + 1..] {
                    assert!(!overlap(part, other), "{part:?} dan {other:?}");
                }
                // Tidak tertutup notch asli.
                let hidden = part.y < NOTCH.height
                    && part.x < NOTCH.width / 2.0
                    && right(part) > -NOTCH.width / 2.0;
                assert!(!hidden, "{part:?}");
            }
        }
    }
}

#[test]
fn title_is_between_the_artwork_and_the_real_notch() {
    let layout = Layout::closed(NOTCH, Sides::Title, Below::Nothing);
    let [title, artist] = title_sides(NOTCH);
    assert!(right(layout.art) < title.x && right(title) < -NOTCH.width / 2.0);
    assert!(NOTCH.width / 2.0 < artist.x && right(artist) < layout.bars.x);
    assert_eq!(layout.art_opacity, 1.0);
}

#[test]
fn message_replaces_the_player() {
    let layout = opened(NOTCH, Body::Message, Sizes::LARGEST, 0.0);
    let message = Columns::new(NOTCH, Sizes::LARGEST, false, false).message();
    assert_eq!(layout.art_opacity, 0.0);
    assert!(message.y > NOTCH.height && bottom(message) < layout.height);
    assert!(layout.height < opened(NOTCH, PLAYING, Sizes::LARGEST, 0.0).height);
    let with_lyrics = opened(NOTCH, Body::Message, Sizes::LARGEST, 60.0);
    assert!(bottom(message) < with_lyrics.lyrics.y);
}

#[test]
fn columns_share_the_open_notch() {
    let body = Header::new(NOTCH).body;
    assert_eq!(
        Columns::new(NOTCH, Sizes::LARGEST, false, false).player,
        body
    );
    for (calendar, mirror) in [(true, false), (false, true), (true, true)] {
        let columns = Columns::new(NOTCH, Sizes::LARGEST, calendar, mirror);
        assert_eq!(columns.calendar.is_some(), calendar);
        assert_eq!(columns.mirror.is_some(), mirror);
        let mut edge = right(columns.player);
        for column in [columns.calendar, columns.mirror].into_iter().flatten() {
            assert!(column.x > edge);
            assert!(column.y >= body.y && bottom(column) <= bottom(body));
            edge = right(column);
        }
        assert_eq!(edge, right(body), "kolom terakhir menempel di tepi");
        // Sampulnya tidak bergeser, dan tombol utamanya selalu muat.
        let player = columns.parts();
        assert_eq!(player.art, Player::new(body, Sizes::LARGEST).art);
        let sizes = [30.0, 40.0, 30.0].map(|side| Size::new(side, side));
        assert!(player.fits(&sizes));
        let layout = opened(NOTCH, Body::Columns, Sizes::LARGEST, 0.0);
        assert!(bottom(columns.message()) < layout.height);
        assert!(columns.message().y > body.y + 40.0);
    }
}

#[test]
fn an_open_volume_slider_pushes_out_the_edges_of_a_narrow_player() {
    use crate::settings::Control::*;
    let chosen = [Shuffle, Previous, PlayPause, Next, Volume];
    let player = |calendar, mirror| Columns::new(NOTCH, Sizes::LARGEST, calendar, mirror).parts();
    let wide = player(false, false).controls(chosen, true);
    assert_eq!(wide.0, chosen);
    // Di samping kalender, kelima tombolnya hanya muat selama slidernya tertutup.
    let (shown, places) = player(true, false).controls(chosen, true);
    assert_eq!(shown, [Empty, Previous, PlayPause, Next, Volume]);
    let (button, slider) = split_volume(places[4]);
    assert!(button.x + button.width <= slider.x);
    assert!(places[3].x + places[3].width <= button.x);
    assert_eq!(player(true, false).controls(chosen, false).0, chosen);
}

#[test]
fn artwork_shrinks_in_place_while_paused() {
    let art = |playing| opened(NOTCH, Body::Player { playing }, Sizes::LARGEST, 0.0).art;
    let (playing, paused) = (art(true), art(false));
    assert!(paused.width < playing.width);
    for (before, after, size) in [
        (playing.x, paused.x, playing.width - paused.width),
        (playing.y, paused.y, playing.height - paused.height),
    ] {
        assert!((after - before - size / 2.0).abs() < 1e-9);
    }
}

#[test]
fn window_fits_the_open_notch() {
    let window = window_size(NOTCH, 120.0);
    let layout = opened(NOTCH, PLAYING, Sizes::LARGEST, 120.0);
    assert!(window.width > layout.width && window.height > layout.height);
}

/// Jendela yang setengahnya bukan angka bulat dilebarkan saat dibulatkan, sedangkan isinya tidak.
#[test]
fn the_window_has_whole_points_on_both_sides_of_the_middle() {
    for width in [185.0, 200.0, 201.5] {
        let window = window_size(Size::new(width, 32.0), 120.0);
        assert_eq!((window.width / 2.0).fract(), 0.0, "{width}");
    }
}

/// Layar 2560 × 1440 dengan taskbar setinggi 48 di bawahnya.
const SCREEN: Size = Size::new(2560.0, 1440.0);
const FREE: Rect = Rect::new(-1280.0, 0.0, 2560.0, 1392.0);

/// Semua notch di satu tempat: yang tertutup, yang berlirik, dan yang terbuka.
fn everywhere(spot: Spot) -> [Layout; 5] {
    let lane = Lane {
        width: LANE_WIDTHS.1,
        height: 24.0,
        song: true,
    };
    [
        Layout::closed(NOTCH, Sides::Empty, Below::Nothing),
        Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS)),
        Layout::closed(NOTCH, Sides::Lyrics(lane), Below::Nothing),
        opened(NOTCH, Body::Message, Sizes::LARGEST, 0.0),
        opened(NOTCH, PLAYING, Sizes::LARGEST, 120.0),
    ]
    .map(|layout| spot.settle(layout))
}

/// Tempat bentuk notch-nya di layar.
fn on_screen(layout: Layout) -> Rect {
    let Size { width, height } = layout.body();
    Rect::new(layout.at.x - width / 2.0, layout.at.y, width, height)
}

fn is_inside(inner: Rect, outer: Rect) -> bool {
    // Sisa pembulatan ke piksel.
    let outer = outer.grown(0.5);
    inner.x >= outer.x
        && inner.y >= outer.y
        && right(inner) <= right(outer)
        && bottom(inner) <= bottom(outer)
}

#[test]
fn the_notch_hangs_from_the_top_center_unless_it_is_moved() {
    // Dock di kiri tidak menggeser notch dari tengah layar.
    let dock = Rect::new(-1200.0, 25.0, 2480.0, 1415.0);
    for free in [FREE, dock] {
        let spot = Spot::new(SCREEN, free, NOTCH, (50.0, 0.0), 1.0);
        assert!(!spot.floats());
        for layout in everywhere(spot) {
            assert_eq!(layout.at, Point::ZERO);
            assert!(!layout.floats);
        }
        let Size { width, height } = window_size(NOTCH, 120.0);
        let window = spot.window(largest_size(NOTCH, 120.0));
        assert_eq!((window.x, window.y), (-width / 2.0, 0.0));
        assert_eq!((window.width, window.height.ceil()), (width, height));
    }
    let middle = Spot::new(SCREEN, dock, NOTCH, (50.0, 50.0), 1.0);
    assert!(everywhere(middle).iter().all(|layout| layout.at.x == 0.0));
}

#[test]
fn a_moved_notch_stays_on_the_screen() {
    let whole = Rect::new(-SCREEN.width / 2.0, 0.0, SCREEN.width, SCREEN.height);
    for across in [0.0, 0.5, 25.0, 50.0, 80.0, 100.0] {
        for down in [0.0, 0.5, 30.0, 75.0, 99.5, 100.0] {
            let spot = Spot::new(SCREEN, FREE, NOTCH, (across, down), 1.0);
            let window = spot.window(largest_size(NOTCH, 120.0));
            assert!(is_inside(window, whole));
            let layouts = everywhere(spot);
            let idle = on_screen(layouts[0]);
            for layout in layouts {
                let body = on_screen(layout);
                let case = (across, down, layout.open);
                if down > 0.0 {
                    assert!(is_inside(body, FREE.grown(-EDGE)), "{case:?}: {body:?}");
                } else {
                    assert_eq!(body.y, 0.0, "{case:?}: menempel di atas");
                    assert!(is_inside(body, whole), "{case:?}: {body:?}");
                }
                assert!(is_inside(body, window), "{case:?}: terpotong jendelanya");
                // Kursor di notch yang tertutup tetap di dalamnya setelah terbuka.
                assert!(is_inside(idle, body), "{case:?}: bergeser dari kursor");
            }
        }
    }
}

#[test]
fn a_notch_in_a_corner_only_grows_away_from_it() {
    let corner = Spot::new(SCREEN, FREE, NOTCH, (100.0, 100.0), 1.0);
    for body in everywhere(corner).map(on_screen) {
        // Notch selebar ganjil bergeser setengah piksel.
        assert!((right(body) - 1272.0).abs() <= 0.5, "{body:?}");
        assert!((bottom(body) - 1384.0).abs() <= 0.5, "{body:?}");
    }
    let top = Spot::new(SCREEN, FREE, NOTCH, (0.0, 0.0), 1.0);
    for layout in everywhere(top) {
        assert!((on_screen(layout).x + 1280.0).abs() <= 0.5);
    }
}

#[test]
fn a_moved_notch_knows_how_far_the_menu_icon_is() {
    let distance = |across, down| {
        let spot = Spot::new(SCREEN, FREE, NOTCH, (across, down), 1.0);
        spot.distance_to(900.0)
    };
    assert_eq!(distance(50.0, 0.0), Some(900.0));
    assert!(distance(70.0, 0.0).unwrap() < 500.0, "lebih dekat");
    assert_eq!(distance(50.0, 20.0), None, "melayang di bawah menu bar");
}

#[test]
fn a_moved_notch_is_on_whole_pixels() {
    for pixels in [1.0, 1.25, 1.5, 2.0] {
        let spot = Spot::new(SCREEN, FREE, NOTCH, (33.5, 66.5), pixels);
        for Point { x, y } in everywhere(spot).map(|layout| layout.at) {
            for value in [x * pixels, y * pixels] {
                assert!((value - value.round()).abs() < 1e-9, "{pixels}: {value}");
            }
        }
    }
}

#[test]
fn a_screen_smaller_than_the_notch_still_shows_its_top() {
    let screen = Size::new(600.0, 200.0);
    let free = Rect::new(-300.0, 0.0, 600.0, 160.0);
    for down in [0.0, 100.0] {
        let spot = Spot::new(screen, free, NOTCH, (100.0, down), 1.0);
        let open = spot.settle(opened(NOTCH, PLAYING, Sizes::LARGEST, 120.0));
        let top = if down > 0.0 { EDGE } else { 0.0 };
        assert_eq!(open.at, Point::new(0.0, top));
        let window = spot.window(largest_size(NOTCH, 120.0));
        assert_eq!(window, Rect::new(-300.0, 0.0, 600.0, 200.0));
    }
}

#[test]
fn outline_always_has_the_same_segments() {
    let kinds = |layout: Layout| {
        layout.outline().map(|segment| match segment {
            Segment::Move(_) => 'm',
            Segment::Line(_) => 'l',
            Segment::Curve { .. } => 'c',
        })
    };
    let closed = Layout::closed(NOTCH, Sides::Empty, Below::Nothing);
    let singing = Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS));
    let open = opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0);
    assert_eq!(kinds(closed), kinds(singing));
    assert_eq!(kinds(closed), kinds(open));
    let floating = Layout {
        floats: true,
        ..open
    };
    assert_eq!(kinds(closed), kinds(floating));
}

#[test]
fn a_floating_notch_is_round_on_every_side() {
    for height in [15.0, NOTCH.height] {
        let notch = Size::new(NOTCH.width, height);
        let layout = Layout {
            floats: true,
            ..Layout::closed(notch, Sides::Empty, Below::Nothing)
        };
        assert_eq!(layout.body(), notch, "tanpa lengkungan luar");
        let points = layout.outline().map(Segment::end);
        for Point { x, y } in points {
            let mirrored = [Point::new(-x, y), Point::new(x, height - y)];
            for other in mirrored {
                let same = |point: &Point| {
                    (point.x - other.x).abs() < 1e-9 && (point.y - other.y).abs() < 1e-9
                };
                assert!(points.iter().any(same), "{other:?} tidak ada");
            }
        }
    }
    // Isinya tetap di dalam bentuknya.
    let open = Layout {
        floats: true,
        ..opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0)
    };
    let half = open.body().width / 2.0;
    assert!(-open.art.x < half && right(open.lyrics) < half);
    assert!(open.hover_area().width < open.width, "tanpa tepi kosong");
}

#[test]
fn outline_touches_every_edge_of_the_layout() {
    for layout in [
        Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS)),
        opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0),
        Layout {
            floats: true,
            ..opened(NOTCH, PLAYING, Sizes::LARGEST, 60.0)
        },
    ] {
        let points = layout.outline().map(Segment::end);
        let most = |value: fn(&Point) -> f64| points.iter().map(value).fold(f64::MIN, f64::max);
        let width = layout.body().width;
        assert_eq!(most(|point| point.x), width / 2.0);
        assert_eq!(most(|point| -point.x), width / 2.0);
        assert_eq!(most(|point| point.y), layout.height);
        assert_eq!(most(|point| -point.y), 0.0);
        assert_eq!(points[0], points[8], "bentuknya tertutup");
    }
}

#[test]
fn lyrics_below_a_closed_notch_can_be_dragged_but_do_not_open_it() {
    let layout = Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS));
    let on_lyrics = Point::new(0.0, layout.lyrics.y + 5.0);
    assert!(layout.hover_area().contains(Point::new(100.0, 0.0)));
    assert!(!layout.hover_area().contains(on_lyrics));
    assert!(layout.has_lyrics_at(on_lyrics));
    assert!(!layout.has_lyrics_at(Point::new(100.0, 0.0)));
    let empty = Layout::closed(NOTCH, Sides::Song, Below::Nothing);
    assert!(!empty.has_lyrics_at(Point::ZERO));
    let open = opened(NOTCH, PLAYING, Sizes::LARGEST, 40.0);
    let lowest = Point::new(0.0, open.height);
    assert!(open.hover_area().contains(lowest));
}

#[test]
fn opens_after_a_pause_and_closes_when_the_cursor_leaves() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut hover = Hover::new(start);
    let mut open = |ms, inside, clicked, hold| {
        let delay = Some(Duration::from_millis(300));
        let pointer = Pointer {
            inside,
            clicked,
            hold,
            delay,
        };
        hover.update(pointer, at(ms));
        hover.open
    };
    assert!(!open(0, true, false, false));
    assert!(!open(200, true, false, false));
    assert!(!open(250, false, false, false), "hanya lewat");
    assert!(!open(300, true, false, false), "hitungan mulai lagi");
    assert!(!open(599, true, false, false));
    assert!(open(600, true, false, false));
    assert!(open(650, false, false, false));
    assert!(open(700, true, false, false), "kembali sebelum menutup");
    assert!(open(800, false, false, false));
    assert!(!open(900, false, false, false), "0,1 detik setelah pergi");
    assert!(open(1000, true, true, false), "klik langsung membuka");
    assert!(open(1100, false, false, true));
    assert!(open(2000, false, false, true), "slider masih digeser");
    assert!(!open(2050, false, false, false));
}

#[test]
fn stays_closed_after_being_dismissed() {
    let start = Instant::now();
    let mut hover = Hover::new(start);
    let mut open = |ms, inside, clicked, delay: Option<u64>, dismiss| {
        let delay = delay.map(Duration::from_millis);
        let pointer = Pointer {
            inside,
            clicked,
            hold: false,
            delay,
        };
        hover.update(pointer, start + Duration::from_millis(ms));
        if dismiss {
            hover.dismiss();
        }
        hover.open
    };
    assert!(open(0, true, true, Some(300), false));
    assert!(!open(100, true, false, Some(300), true));
    assert!(
        !open(900, true, false, Some(300), false),
        "kursor belum pergi"
    );
    assert!(!open(1000, false, false, Some(300), false));
    assert!(!open(1100, true, false, Some(300), false));
    assert!(open(1400, true, false, Some(300), false));
    assert!(open(1900, false, false, None, false));
    assert!(!open(2000, false, false, None, false));
    assert!(!open(2100, true, false, None, false));
    assert!(!open(2900, true, false, None, false), "hanya dengan klik");
    assert!(
        !open(3000, true, false, Some(300), false),
        "hitungan baru mulai"
    );
    assert!(open(3300, true, false, Some(300), false));
}
