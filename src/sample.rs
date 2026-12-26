//! The offline account has its own identity, timeline and reactions.
use crate::model::{Media, Metrics, Post, User, now};
use std::rc::Rc;

pub fn guest() -> User {
    User {
        id: "me".into(),
        name: "Alex Reed".into(),
        username: "alexreed".into(),
        profile_image_url: "me".into(),
        profile_banner_url: "city".into(),
        description: "Exploring Xen in offline mode. Posts and reactions stay on this device."
            .into(),
        ..User::default()
    }
}

pub fn timeline() -> Vec<Rc<Post>> {
    let person =
        |id: &str, name: &str, username: &str, banner: &str, bio: &str, following, followers| {
            User {
                id: id.into(),
                name: name.into(),
                username: username.into(),
                verified: id != "maya",
                profile_image_url: id.into(),
                profile_banner_url: banner.into(),
                description: bio.into(),
                public_metrics: Metrics {
                    following_count: following,
                    followers_count: followers,
                },
                ..User::default()
            }
        };
    let people = [
        person(
            "lena",
            "Lena Park",
            "lenapark",
            "lake",
            "Landscape photographer. Usually out before sunrise.",
            324,
            24716,
        ),
        person(
            "kai",
            "Noah Ellis",
            "noahellis",
            "",
            "Building things for the small screen.",
            761,
            1353,
        ),
        person(
            "maya",
            "Maya Brooks",
            "mayab",
            "city",
            "Film and digital. New York City.",
            427,
            5041,
        ),
        person(
            "leo",
            "Leo Chen",
            "leoc",
            "ridge",
            "On the trail.",
            81,
            1420,
        ),
    ];
    let photo = |name: &str, alt: &str| Media {
        url: name.into(),
        alt: alt.into(),
        ..Media::default()
    };
    let time = now();
    let post =
        |id: usize, minutes: i64, text: &str, [replies, reposts, likes, views]: [u64; 4]| Post {
            id: format!("sample{id}"),
            author: people[(id - 1) % 4].clone(),
            created: time - 60_000 * minutes,
            text: text.into(),
            replies,
            reposts,
            likes,
            views,
            ..Post::default()
        };
    vec![
        Post {
            media: vec![photo("peaks", "The Milky Way above the mountain peaks")],
            ..post(1, 8, "The Milky Way over the Dolomites. Worth every minute in the cold.", [86, 342, 5230, 98200])
        },
        post(2, 23, "I moved all my social apps off my home screen. Now I open the weather app 40 times a day.", [124, 619, 8240, 215400]),
        Post {
            media: vec![photo("city", "The skyline of Manhattan at dusk")],
            ..post(3, 47, "Blue hour in Manhattan, right after the rain.", [31, 158, 2180, 46100])
        },
        Post {
            media: vec![photo("ridge", "The mountains along the trail"), photo("lake", "A lake in the valley"), photo("peaks", "Stars above the peaks")],
            ..post(4, 74, "Just one more switchback, I said. About twelve switchbacks ago.", [14, 62, 917, 19200])
        },
        post(5, 112, "My favorite part of a sunrise shoot is the walk back to town when the bakeries are opening.", [24, 71, 1190, 20660]),
        Post {
            reply_to: Some("sample1".into()),
            ..post(6, 136, "@alexreed Which lens did you end up taking on that trip?", [2, 0, 12, 270])
        },
        Post {
            media: vec![photo("lake", "Mountains reflected in a lake")],
            ..post(7, 191, "A very quiet morning at the lake.", [45, 212, 3310, 53110])
        },
        Post {
            reply_to: Some("sample4".into()),
            ..post(8, 260, "@alexreed I’ll send you the route. The last mile is the best part.", [1, 0, 7, 175])
        }
    ].into_iter().map(Rc::new).collect()
}
