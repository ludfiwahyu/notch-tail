use std::time::Instant;

use super::*;
use crate::settings::Range;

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
        let layout = Layout::open(notch, PLAYING, size, 60.0);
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
    let largest = Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 60.0);
    for size in player_sizes() {
        let shelf = Layout::open(NOTCH, Body::Shelf, size, 0.0);
        assert_eq!(shelf.height, 190.0);
        let layout = Layout::open(NOTCH, PLAYING, size, 60.0);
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

#[test]
fn small_covers_have_smaller_corners() {
    let radius = |cover| {
        let sizes = Sizes::new(cover, Sizes::LARGEST.player);
        Layout::open(NOTCH, PLAYING, sizes, 0.0).art_radius()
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
        let open = Layout::open(notch, PLAYING, Sizes::LARGEST, 60.0);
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
        let area = player.pad();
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
        let open = Layout::open(NOTCH, PLAYING, sizes, 60.0);
        assert!(!overlap(area, open.lyrics) && right(area) < open.width / 2.0);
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
        let open = Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 0.0);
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
    let layout = Layout::open(NOTCH, Body::Message, Sizes::LARGEST, 0.0);
    let message = Columns::new(NOTCH, Sizes::LARGEST, false, false).message();
    assert_eq!(layout.art_opacity, 0.0);
    assert!(message.y > NOTCH.height && bottom(message) < layout.height);
    assert!(layout.height < Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 0.0).height);
    let with_lyrics = Layout::open(NOTCH, Body::Message, Sizes::LARGEST, 60.0);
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
        let layout = Layout::open(NOTCH, Body::Columns, Sizes::LARGEST, 0.0);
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
    let art = |playing| Layout::open(NOTCH, Body::Player { playing }, Sizes::LARGEST, 0.0).art;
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
    let layout = Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 120.0);
    assert!(window.width > layout.width && window.height > layout.height);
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
    let open = Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 60.0);
    assert_eq!(kinds(closed), kinds(singing));
    assert_eq!(kinds(closed), kinds(open));
}

#[test]
fn outline_touches_every_edge_of_the_layout() {
    for layout in [
        Layout::closed(NOTCH, Sides::Song, Below::Lyrics(LYRICS)),
        Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 60.0),
    ] {
        let points = layout.outline().map(Segment::end);
        let most = |value: fn(&Point) -> f64| points.iter().map(value).fold(f64::MIN, f64::max);
        assert_eq!(most(|point| point.x), layout.width / 2.0);
        assert_eq!(most(|point| -point.x), layout.width / 2.0);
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
    let open = Layout::open(NOTCH, PLAYING, Sizes::LARGEST, 40.0);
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
