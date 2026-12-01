//! Daily Word: our five-letter word game. Same three words for everyone each day, English or Turkish, played in
//! order; the server keeps the answers, checks every guess and gives the clues, so this is the board, the keyboard
//! and the scoreboards.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::Id;
use laklak_proto::word::{self, Mark, Overview, Status};

use super::Avatar;
use super::icons::Icon;
use crate::store::store;
use crate::i18n::text as tt;
use crate::{api, util};

/// Keyboard rows: English QWERTY, Turkish Q (no q, w, x in Turkish words).
fn rows(lang: &str) -> [&'static str; 3] {
    if lang == "tr" { ["ertyuıopğü", "asdfghjklşi", "zcvbnmöç"] } else { ["qwertyuiop", "asdfghjkl", "zxcvbnm"] }
}

fn alphabet(lang: &str) -> String {
    rows(lang).concat()
}

fn praise(tries: usize) -> String {
    match tries {
        1..=6 => tt(&format!("word.praise.p{tries}"), &[]),
        _ => tt("word.praise.done", &[]),
    }
}

fn mark_class(m: Mark) -> &'static str {
    match m {
        Mark::Correct => "correct",
        Mark::Present => "present",
        Mark::Absent => "absent",
    }
}

fn countdown(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The word you're on: the first of the day's words not finished yet.
fn current(o: &Overview) -> u8 {
    let w = &o.today.words;
    w.iter().position(|r| r.status == Status::Playing).unwrap_or(w.len()).min(word::WORDS - 1) as u8 + 1
}

#[component]
pub fn WordGame(space: Option<Id>) -> impl IntoView {
    let s = store();
    let lang = RwSignal::new(
        util::storage_get("laklak.word.lang").filter(|l| l == "en" || l == "tr").unwrap_or_else(|| if crate::i18n::current() == "tr" { "tr" } else { "en" }.into()),
    );
    let colorblind = RwSignal::new(util::storage_get("laklak.word.colorblind").is_some_and(|v| v == "1"));
    let hard = RwSignal::new(util::storage_get("laklak.word.hard").is_some_and(|v| v == "1"));
    let data = RwSignal::new(None::<Overview>);
    let input = RwSignal::new(String::new());
    let note = RwSignal::new(None::<String>);
    let shake = RwSignal::new(false);
    let revealing = RwSignal::new(None::<usize>);
    let busy = RwSignal::new(false);
    let tab = RwSignal::new("play");
    // Which of today's words is on the board (None: the one you're on).
    let shown = RwSignal::new(None::<u8>);
    let period = RwSignal::new("week");
    let now = RwSignal::new(0i64);

    let load = move || {
        let l = lang.get_untracked();
        spawn_local(async move {
            let q = space.map(|s| format!("&space_id={s}")).unwrap_or_default() + &shown.get_untracked().map(|k| format!("&word={k}")).unwrap_or_default();
            match api::get::<Overview>(&format!("/api/games/word?lang={l}{q}")).await {
                Ok(o) => {
                    input.set(String::new());
                    data.set(Some(o));
                }
                Err(e) => store().error(e),
            }
        });
    };
    load();
    Effect::new(move |prev: Option<String>| {
        let l = lang.get();
        if prev.is_some_and(|p| p != l) {
            util::storage_set("laklak.word.lang", &l);
            data.set(None);
            shown.set(None);
            load();
        }
        l
    });
    // The countdown to the next puzzle.
    let started = js_sys::Date::now() as i64;
    let tick = leptos::prelude::set_interval_with_handle(move || now.set(js_sys::Date::now() as i64 - started), std::time::Duration::from_secs(1)).ok();
    on_cleanup(move || {
        if let Some(t) = tick {
            t.clear();
        }
    });

    let say = move |text: String| {
        note.set(Some(text));
        set_timeout(move || note.set(None), std::time::Duration::from_millis(1800));
    };
    let playing = move || data.with(|d| d.as_ref().is_some_and(|o| o.today.status == Status::Playing));
    let submit = move || {
        let word = input.get_untracked();
        if busy.get_untracked() || !playing() {
            return;
        }
        if word.chars().count() < word::LENGTH {
            shake.set(true);
            set_timeout(move || shake.set(false), std::time::Duration::from_millis(500));
            say(tt("word.not_enough", &[]));
            return;
        }
        busy.set(true);
        let body = word::GuessReq { lang: lang.get_untracked(), word, hard: hard.get_untracked(), space_id: space };
        spawn_local(async move {
            match api::call::<_, Overview>("POST", "/api/games/word/guess", &body).await {
                Ok(o) => {
                    let row = o.today.guesses.len().saturating_sub(1);
                    let status = o.today.status;
                    let answer = o.today.answer.clone().unwrap_or_default();
                    let lang_now = o.today.lang.clone();
                    input.set(String::new());
                    revealing.set(Some(row));
                    data.set(Some(o));
                    set_timeout(move || {
                        revealing.set(None);
                        match status {
                            Status::Won => say(praise(row + 1)),
                            Status::Lost => say(word::display(&lang_now, &answer)),
                            Status::Playing => {}
                        }
                    }, std::time::Duration::from_millis(1700));
                }
                Err(e) => {
                    shake.set(true);
                    set_timeout(move || shake.set(false), std::time::Duration::from_millis(500));
                    let m = e.message;
                    let mut c = m.chars();
                    say(c.next().map(|f| crate::i18n::upper(&f.to_string(), crate::i18n::current()) + c.as_str()).unwrap_or_default());
                }
            }
            busy.set(false);
        });
    };
    let show = move |k: u8| {
        shown.set(Some(k));
        load();
    };
    let take_clue = move |clue: word::Clue| {
        if busy.get_untracked() || !playing() {
            return;
        }
        busy.set(true);
        let body = word::ClueReq { lang: lang.get_untracked(), clue, space_id: space };
        spawn_local(async move {
            match api::call::<_, Overview>("POST", "/api/games/word/clue", &body).await {
                Ok(o) => data.set(Some(o)),
                Err(e) => store().error(e),
            }
            busy.set(false);
        });
    };
    let press = move |key: String| {
        if !playing() || revealing.get_untracked().is_some() {
            return;
        }
        match key.as_str() {
            "Enter" => submit(),
            "Backspace" => input.update(|w| {
                w.pop();
            }),
            k => {
                let l = lang.get_untracked();
                let c = word::normalize(&l, k);
                if c.chars().count() == 1 && alphabet(&l).contains(&c) && input.with_untracked(|w| w.chars().count()) < word::LENGTH {
                    input.update(|w| w.push_str(&c));
                }
            }
        }
    };
    // Best mark per letter, for the keyboard.
    let key_mark = move |c: char| {
        data.with(|d| {
            d.as_ref().and_then(|o| {
                o.today.guesses.iter().flat_map(|g| g.word.chars().zip(g.marks.iter().copied())).filter(|(x, _)| *x == c).map(|(_, m)| m).min_by_key(|m| match m {
                    Mark::Correct => 0,
                    Mark::Present => 1,
                    Mark::Absent => 2,
                })
            })
        })
    };
    let game_ref = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(el) = game_ref.get() {
            let _ = el.focus();
        }
    });
    let channel_name = move || {
        space.and_then(|sp| s.space(sp)).and_then(|sp| sp.game_channel_id).and_then(|c| s.channel(c)).map(|c| c.name)
    };

    view! {
        <div class="word-game" class:colorblind=move || colorblind.get() tabindex="0" node_ref=game_ref
            on:keydown=move |e: leptos::ev::KeyboardEvent| {
                let k = e.key();
                if e.ctrl_key() || e.meta_key() || e.alt_key() || tab.get_untracked() != "play"
                    || !(k == "Enter" || k == "Backspace" || (k.chars().count() == 1 && k != " ")) { return; }
                e.prevent_default();
                e.stop_propagation();
                press(k);
            }>
            <header class="word-head">
                <div class="word-title">
                    <span class="word-logo"><Icon name="grid" size=20/></span>
                    <b>"Daily Word"</b>
                    <span class="muted">{move || data.with(|d| d.as_ref().map(|o| format!("#{}", o.today.number)).unwrap_or_default())}</span>
                </div>
                <div class="word-langs">
                    {word::LANGS.into_iter().map(|(code, name, _)| view! {
                        <button class:active=move || lang.get() == code on:click=move |_| lang.set(code.into())>{name}</button>
                    }).collect_view()}
                </div>
                <div class="tabs word-tabs">
                    {["play", "stats", "board"].into_iter().map(|id| view! {
                        <button class:active=move || tab.get() == id on:click=move |_| tab.set(id)>{move || tt(&format!("word.tab.{id}"), &[])}</button>
                    }).collect_view()}
                </div>
                <button class="icon-btn" title=move || tt("word.close", &[]) on:click=move |_| store().modal.set(None)><Icon name="x"/></button>
            </header>

            {move || data.get().is_some().then(|| view! {
                <div class="word-players">
                    {move || data.with(|d| d.as_ref().map(|o| o.players.clone()).unwrap_or_default()).into_iter().map(|p| {
                        let label = match p.status {
                            Status::Playing => format!("{}/{} …", p.done, word::WORDS),
                            _ => tt("word.player_points", &[("points", &p.points.to_string())]),
                        };
                        let cls = match p.status { Status::Won => "won", Status::Lost => "lost", Status::Playing => "playing" };
                        view! {
                            <span class=format!("word-player {cls}") title=move || s.name(p.user_id, space)>
                                <Avatar user=p.user_id size=24 space=space/><span>{label}</span>
                            </span>
                        }
                    }).collect_view()}
                    {move || data.with(|d| d.as_ref().is_some_and(|o| o.players.is_empty())).then(|| view! { <span class="muted small">{move || tt("word.nobody", &[])}</span> })}
                </div>
            })}

            {move || note.get().map(|n| view! { <div class="word-note">{n}</div> })}

            {move || match tab.get() {
                "stats" => view! { <WordStats data=data/> }.into_any(),
                "board" => view! { <WordStandings data=data period=period space=space/> }.into_any(),
                _ => view! {
                    <div class="word-strip">
                        {(1..=word::WORDS as u8).map(|k| view! {
                            <button class=move || data.with(|d| {
                                    let Some(o) = d.as_ref() else { return String::new() };
                                    let state = match o.today.words.get(usize::from(k) - 1).map(|w| w.status) {
                                        Some(Status::Won) => "won",
                                        Some(Status::Lost) => "lost",
                                        _ => "",
                                    };
                                    format!("word-pill {state}{}", if o.today.word == k { " active" } else { "" })
                                })
                                title=move || tt("word.word_n", &[("n", &k.to_string())])
                                prop:disabled=move || data.with(|d| d.as_ref().is_none_or(|o| k > current(o)))
                                on:click=move |_| show(k)>{k}</button>
                        }).collect_view()}
                        <span class="grow"></span>
                        {move || playing().then(|| {
                            let used = move |f: fn(&word::Today) -> bool| data.with(|d| d.as_ref().is_some_and(|o| f(&o.today)));
                            view! {
                                <button class="word-clue" title=move || tt("word.clue.cost", &[]) prop:disabled=move || used(|t| t.letter.is_some())
                                    on:click=move |_| take_clue(word::Clue::Letter)>{move || tt("word.clue.letter", &[])}</button>
                                <button class="word-clue" title=move || tt("word.clue.cost", &[]) prop:disabled=move || used(|t| t.hint.is_some())
                                    on:click=move |_| take_clue(word::Clue::Hint)>{move || tt("word.clue.hint", &[])}</button>
                            }
                        })}
                    </div>
                    {move || data.with(|d| d.as_ref().and_then(|o| {
                        let t = &o.today;
                        let mut parts = vec![];
                        if let Some((pos, letter)) = &t.letter {
                            parts.push(tt("word.clue.letter_is", &[("pos", &(pos + 1).to_string()), ("letter", letter)]));
                        }
                        if let Some(h) = &t.hint {
                            parts.push(format!("💡 {h}"));
                        }
                        (!parts.is_empty()).then(|| view! { <div class="word-clues">{parts.join(" · ")}</div> })
                    }))}
                    <div class="word-board">
                        {(0..word::TRIES).map(|r| view! {
                            <div class="word-row" class:shake=move || shake.get() && data.with(|d| d.as_ref().map_or(0, |o| o.today.guesses.len())) == r
                                class:flipping=move || revealing.get() == Some(r)
                                class:win=move || revealing.get().is_none() && data.with(|d| d.as_ref().is_some_and(|o| o.today.status == Status::Won && o.today.guesses.len() == r + 1))>
                                {(0..word::LENGTH).map(|i| {
                                    let tile = move || data.with(|d| {
                                        let Some(o) = d.as_ref() else { return (String::new(), None) };
                                        let l = o.today.lang.clone();
                                        match o.today.guesses.get(r) {
                                            Some(g) => (g.word.chars().nth(i).map(|c| word::display(&l, &c.to_string())).unwrap_or_default(), g.marks.get(i).copied()),
                                            None if r == o.today.guesses.len() => (input.with(|w| w.chars().nth(i).map(|c| word::display(&l, &c.to_string())).unwrap_or_default()), None),
                                            None => (String::new(), None),
                                        }
                                    });
                                    view! {
                                        <div class=move || {
                                            let (letter, mark) = tile();
                                            let mut c = String::from("word-tile");
                                            if !letter.is_empty() { c += " filled"; }
                                            if let Some(m) = mark { c += " "; c += mark_class(m); }
                                            c
                                        } style:animation-delay=format!("{}ms", i * 260)>{move || tile().0}</div>
                                    }
                                }).collect_view()}
                            </div>
                        }).collect_view()}
                    </div>
                    {move || data.with(|d| d.as_ref().filter(|o| o.today.status != Status::Playing && !o.today.day_done()).map(|o| {
                        let next = o.today.word + 1;
                        view! {
                            <div class="word-done">
                                <div class="muted small">{tt("word.word_n", &[("n", &o.today.word.to_string())])}</div>
                                <button class="btn" on:click=move |_| show(next)>{move || tt("word.next_word", &[])}</button>
                            </div>
                        }
                    }))}
                    {move || data.with(|d| d.as_ref().filter(|o| o.today.day_done()).map(|o| {
                        let text = o.today.share.clone().unwrap_or_default();
                        let next = o.today.next_in_ms;
                        let total: i64 = o.today.words.iter().map(|w| w.points).sum();
                        view! {
                            <div class="word-done">
                                <div>
                                    <div class="word-total">{tt("word.day_total", &[("points", &total.to_string()), ("max", &(word::WORDS * 6).to_string())])}</div>
                                    <div class="muted small">{move || tt("word.next_in", &[])}</div>
                                    <div class="word-countdown">{move || countdown(next - now.get())}</div>
                                </div>
                                <div class="word-done-actions">
                                    <button class="btn" on:click=move |_| { util::copy_text(&text); store().toast(tt("word.copied", &[]), false); }>
                                        <Icon name="link" size=16/>" "{move || tt("word.copy", &[])}
                                    </button>
                                    <div class="muted small">{move || match channel_name() {
                                        Some(c) => tt("word.posted", &[("name", &c)]),
                                        None => tt("word.admins", &[]),
                                    }}</div>
                                </div>
                            </div>
                        }
                    }))}
                    // Only while there is a word to type: a finished one shows its result row instead, and the keys
                    // would push the window past short screens.
                    <div class="word-keys" style:display=move || {
                        if data.with(|d| d.as_ref().is_some_and(|o| o.today.status != Status::Playing)) { "none" } else { "" }
                    }>
                        {move || {
                            let l = lang.get();
                            rows(&l).into_iter().enumerate().map(|(i, row)| view! {
                                <div class="word-keyrow">
                                    {(i == 2).then(|| view! { <button class="word-key wide" on:click=move |_| press("Enter".into())>"ENTER"</button> })}
                                    {row.chars().map(|c| {
                                        let l2 = l.clone();
                                        view! {
                                            <button class=move || format!("word-key {}", key_mark(c).map(mark_class).unwrap_or(""))
                                                on:click=move |_| press(c.to_string())>{word::display(&l2, &c.to_string())}</button>
                                        }
                                    }).collect_view()}
                                    {(i == 2).then(|| view! { <button class="word-key wide" title=move || tt("word.delete", &[]) on:click=move |_| press("Backspace".into())>"⌫"</button> })}
                                </div>
                            }).collect_view()
                        }}
                    </div>
                    <div class="word-options">
                        <label class="check" title=move || tt("word.hard_tip", &[])>
                            <input type="checkbox" prop:checked=move || hard.get()
                                prop:disabled=move || data.with(|d| d.as_ref().is_some_and(|o| !o.today.guesses.is_empty()))
                                on:change=move |e| { let v = event_target_checked(&e); hard.set(v); util::storage_set("laklak.word.hard", if v { "1" } else { "0" }); }/>
                            {move || tt("word.hard", &[])}
                        </label>
                        <label class="check">
                            <input type="checkbox" prop:checked=move || colorblind.get()
                                on:change=move |e| { let v = event_target_checked(&e); colorblind.set(v); util::storage_set("laklak.word.colorblind", if v { "1" } else { "0" }); }/>
                            {move || tt("word.contrast", &[])}
                        </label>
                    </div>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
fn WordStats(data: RwSignal<Option<Overview>>) -> impl IntoView {
    view! {
        {move || data.get().map(|o| {
            let st = o.stats.clone();
            let win = if st.played > 0 { st.won * 100 / st.played } else { 0 };
            let top = st.distribution.iter().copied().max().unwrap_or(0).max(1);
            let today = (o.today.status == Status::Won).then_some(o.today.guesses.len());
            view! {
                <div class="word-stats">
                    <div class="word-numbers">
                        {[(st.played.to_string(), "word.stats.played"), (win.to_string(), "word.stats.win"), (st.current_streak.to_string(), "word.stats.streak"), (st.max_streak.to_string(), "word.stats.best")]
                            .into_iter().map(|(n, l)| view! { <div><b>{n}</b><span>{move || tt(l, &[])}</span></div> }).collect_view()}
                    </div>
                    <h3>{move || tt("word.stats.distribution", &[])}</h3>
                    {st.distribution.iter().enumerate().map(|(i, n)| {
                        let pct = (n * 100 / top).max(7);
                        view! {
                            <div class="word-bar">
                                <span>{i + 1}</span>
                                <div class="word-bar-fill" class:today=today == Some(i + 1) style:width=format!("{pct}%")>{*n}</div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }
        })}
    }
}

#[component]
fn WordStandings(data: RwSignal<Option<Overview>>, period: RwSignal<&'static str>, space: Option<Id>) -> impl IntoView {
    let s = store();
    view! {
        <div class="word-standings">
            <div class="tabs">
                {["week", "month", "all"].into_iter().map(|id| view! {
                    <button class:active=move || period.get() == id on:click=move |_| period.set(id)>{move || tt(&format!("word.period.{id}"), &[])}</button>
                }).collect_view()}
            </div>
            <p class="muted small">{move || tt("word.points", &[])}</p>
            {move || {
                let list = data.with(|d| d.as_ref().map(|o| match period.get() {
                    "month" => o.month.clone(),
                    "all" => o.all_time.clone(),
                    _ => o.week.clone(),
                }).unwrap_or_default());
                if list.is_empty() {
                    return view! { <p class="muted">{tt("word.empty", &[])}</p> }.into_any();
                }
                list.into_iter().enumerate().map(|(i, e)| {
                    let medal = if e.points > 0 { ["🥇", "🥈", "🥉"].get(i).copied().unwrap_or("") } else { "" };
                    view! {
                        <div class="word-standing">
                            <span class="word-rank">{if medal.is_empty() { (i + 1).to_string() } else { medal.to_string() }}</span>
                            <Avatar user=e.user_id size=28 space=space/>
                            <span class="grow ellipsis">{s.name(e.user_id, space)}</span>
                            <span class="muted small">{tt("word.won", &[("won", &e.won.to_string()), ("played", &e.played.to_string())])}</span>
                            <b class="word-points">{e.points}</b>
                        </div>
                    }
                }).collect_view().into_any()
            }}
        </div>
    }
}
