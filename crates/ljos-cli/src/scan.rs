//! Human pages for search, recall, ready, and the hook.
//!
//! Each line fits [`COLS`]. The pages name the place and say shown N of M.
//! A search page names the command that lists the rest. A ready page that
//! leaves tickets off ends with `--limit`, `--all`, `-p`, `--unclaimed`
//! and `--mine`.
//! The ranker score stays off the page. `--json` and the MCP rows do not
//! use this module. A pipe, and `NO_COLOR`, carry no ANSI.

pub use crate::output_wrap::Width;

/// Columns a human page fits, including a pipe read in an 80-column terminal.
pub const COLS: usize = 80;

/// What a text page prints when a ticket has no title.
/// JSON keeps the empty string.
pub const NO_TITLE: &str = "(no title)";

const TITLE_CUT: &str = "...";

/// A title that stays on one ticket line.
///
/// A blank title is [`NO_TITLE`]. A title longer than `room` columns is cut
/// with `...`. The cut counts characters, so a letter such as `Þ` is one
/// column. `room` of zero yields an empty string.
#[must_use]
pub fn fit_title(title: &str, room: usize) -> String {
    let flat = title.replace(['\n', '\r', '\t'], " ");
    let flat = flat.trim();
    if flat.is_empty() {
        if NO_TITLE.chars().count() <= room {
            return NO_TITLE.to_string();
        }
        return NO_TITLE.chars().take(room).collect();
    }
    if flat.chars().count() <= room {
        return flat.to_string();
    }
    let dots = TITLE_CUT.chars().count();
    if room <= dots {
        return flat.chars().take(room).collect();
    }
    let mut cut: String = flat.chars().take(room - dots).collect();
    cut.push_str(TITLE_CUT);
    cut
}

/// `lead` and the title on one line of at most `cols` columns.
///
/// `lead` includes the spaces before the title. The title is not wrapped
/// onto the next line. A blank title is [`NO_TITLE`].
fn line_with_title(lead: &str, title: &str, cols: usize) -> String {
    let room = cols.saturating_sub(lead.chars().count());
    format!("{lead}{}", fit_title(title, room))
}

/// `lead` and the title on one line of at most [`COLS`] columns, the
/// title cut with `...`, at [`Width::FIXED`]. At a terminal width the
/// title wraps under `lead`, indented to the title's column.
#[must_use]
pub fn line_with_title_for(lead: &str, title: &str, width: Width) -> String {
    let Some(cols) = width.terminal() else {
        return line_with_title(lead, title, COLS);
    };
    let title = if title.trim().is_empty() {
        NO_TITLE
    } else {
        title
    };
    let cont = " ".repeat(crate::output_wrap::prose_display_width(lead));
    crate::output_wrap::wrap_hanging_prose(title, cols, lead, &cont)
}

/// Whether `line` fits on one line at `width`: [`COLS`] characters at
/// [`Width::FIXED`], else that many display columns.
#[must_use]
pub fn fits_for(line: &str, width: Width) -> bool {
    !line.contains('\n')
        && match width.terminal() {
            Some(cols) => crate::output_wrap::prose_display_width(line) <= cols,
            None => line.chars().count() <= COLS,
        }
}

/// Whether a human page may keep ANSI. `NO_COLOR` set to a non-empty
/// value turns color off, and so does a stdout that is not a terminal.
#[must_use]
pub fn color_allowed(stdout_is_tty: bool) -> bool {
    if std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        return false;
    }
    stdout_is_tty
}

/// `text` as a reader of a pipe or a `NO_COLOR` terminal should see it.
#[must_use]
pub fn for_reader(text: &str, allow_color: bool) -> String {
    if allow_color {
        text.to_string()
    } else {
        strip_ansi(text)
    }
}

/// Drop CSI and OSC sequences. Other characters stay.
#[must_use]
pub fn strip_ansi(text: &str) -> String {
    crate::output_wrap::strip_ansi(text)
}

/// [`crate::output_wrap::wrap_prose`] at a terminal width, and each line
/// at most [`COLS`] characters at [`Width::FIXED`].
#[must_use]
pub fn wrap_for(text: &str, width: Width) -> String {
    match width.terminal() {
        Some(cols) => crate::output_wrap::wrap_prose(text, Some(cols)),
        None => wrap(text, COLS),
    }
}

/// [`crate::output_wrap::wrap_prose`] at a terminal width. At
/// [`Width::FIXED`] the text is unchanged.
#[must_use]
pub fn wrap_on_terminal(text: &str, width: Width) -> String {
    crate::output_wrap::wrap_prose(text, width.terminal())
}

/// `line` under a hanging prefix: at most [`COLS`] characters at
/// [`Width::FIXED`], else [`crate::output_wrap::wrap_hanging_prose`] at the
/// terminal width.
#[must_use]
pub fn wrap_hang_for(line: &str, width: Width, first: &str, cont: &str) -> String {
    match width.terminal() {
        Some(cols) => {
            crate::output_wrap::wrap_hanging_prose(&line.replace('\t', " "), cols, first, cont)
        }
        None => wrap_hang(line, COLS, first, cont),
    }
}

/// Wrap `text` so each line is at most `cols` characters. A tab is a
/// space. A word longer than the line breaks. Continuation keeps a
/// leading run of spaces.
fn wrap(text: &str, cols: usize) -> String {
    let cols = cols.max(1);
    let mut out = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let flat = line.replace('\t', " ");
        push_wrapped(&mut out, &flat, cols);
    }
    out
}

/// Wrap `line` under a hanging prefix. The prefix counts toward `cols`.
fn wrap_hang(line: &str, cols: usize, first: &str, cont: &str) -> String {
    let cols = cols.max(1);
    let room = cols.saturating_sub(first.chars().count()).max(1);
    let body = wrap(&line.replace('\t', " "), room);
    let mut out = String::new();
    for (index, part) in body.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
            out.push_str(cont);
        } else {
            out.push_str(first);
        }
        out.push_str(part);
    }
    out
}

fn push_wrapped(out: &mut String, line: &str, cols: usize) {
    if line.chars().count() <= cols {
        out.push_str(line);
        return;
    }
    let indent_len = line.chars().take_while(|ch| *ch == ' ').count();
    let indent_len = if indent_len + 8 > cols { 0 } else { indent_len };
    let indent = " ".repeat(indent_len);
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.is_empty() {
        out.push_str(&break_word(line, cols));
        return;
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in words {
        let piece = if current.is_empty() {
            format!("{indent}{word}")
        } else {
            format!("{current} {word}")
        };
        if piece.chars().count() <= cols {
            current = piece;
        } else if current.is_empty() {
            lines.push(break_word(&piece, cols));
        } else {
            lines.push(std::mem::take(&mut current));
            let next = format!("{indent}{word}");
            if next.chars().count() <= cols {
                current = next;
            } else {
                lines.push(break_word(&next, cols));
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    out.push_str(&lines.join("\n"));
}

/// Break a token that does not fit. A URL breaks after `/`, `?`, `&`, `=`
/// or `#`. A hyphen, underscore or dot is the next place. Only a run with
/// none of those ends a line with `\`, so the rest is visibly the same word.
fn break_word(text: &str, cols: usize) -> String {
    if text.chars().count() <= cols {
        return text.to_string();
    }
    let indent_len = text.chars().take_while(|ch| *ch == ' ').count();
    let indent = " ".repeat(indent_len);
    let room = cols.saturating_sub(indent_len).max(1);
    let mut lines = Vec::new();
    let mut current = indent.clone();
    for piece in soft_pieces(text.trim_start_matches(' ')) {
        place_piece(&mut lines, &mut current, &indent, room, &piece);
    }
    if current.chars().count() > indent_len {
        lines.push(current);
    }
    lines.join("\n")
}

fn soft_pieces(word: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in word.chars() {
        cur.push(ch);
        if matches!(ch, '/' | '?' | '&' | '=' | '#') {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let mut out = Vec::new();
    for part in parts {
        let mut cur = String::new();
        for ch in part.chars() {
            cur.push(ch);
            if matches!(ch, '-' | '_' | '.') && cur.chars().count() > 1 {
                out.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

fn place_piece(
    lines: &mut Vec<String>,
    current: &mut String,
    indent: &str,
    room: usize,
    piece: &str,
) {
    let indent_len = indent.chars().count();
    if current.chars().count() > indent_len
        && current.chars().count() + piece.chars().count() > indent_len + room
    {
        lines.push(std::mem::take(current));
        current.push_str(indent);
    }
    if piece.chars().count() <= room {
        current.push_str(piece);
        return;
    }
    let mut rest = piece;
    while !rest.is_empty() {
        if current.chars().count() > indent_len {
            lines.push(std::mem::take(current));
            current.push_str(indent);
        }
        let take = room.min(rest.chars().count());
        let more = rest.chars().count() > take;
        let cut = if more {
            take.saturating_sub(1).max(1)
        } else {
            take
        };
        let (head, tail) = split_at_chars(rest, cut);
        current.push_str(head);
        if more {
            current.push('\\');
            lines.push(std::mem::take(current));
            current.push_str(indent);
        }
        rest = tail;
    }
}

fn split_at_chars(text: &str, n: usize) -> (&str, &str) {
    match text.char_indices().nth(n) {
        Some((index, _)) => text.split_at(index),
        None => (text, ""),
    }
}

/// The first eight characters, which `ljos forget` accepts as an id.
#[must_use]
pub fn short_id(id: &str) -> &str {
    prefix_of(id, 8)
}

/// A prefix of `id`, at least eight characters when `id` is that long,
/// long enough that every id in the list has its own. `ljos forget`
/// accepts the eight-character prefix, and a longer one when several
/// memories share those eight.
#[must_use]
pub fn unique_prefixes<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let ids: Vec<&str> = ids.into_iter().map(str::trim).collect();
    let widest = ids.iter().map(|id| id.chars().count()).max().unwrap_or(0);
    let mut len = 8.min(widest);
    while len < widest {
        let mut seen = std::collections::BTreeSet::new();
        let clash = ids.iter().filter(|id| !id.is_empty()).any(|id| {
            let short = prefix_of(id, len);
            !seen.insert(short)
        });
        if !clash {
            break;
        }
        len += 1;
    }
    ids.iter()
        .map(|id| prefix_of(id, len).to_string())
        .collect()
}

fn prefix_of(id: &str, len: usize) -> &str {
    let id = id.trim();
    match id.char_indices().nth(len) {
        Some((index, _)) => &id[..index],
        None => id,
    }
}

/// The id `ljos search` prints.
///
/// The shortest prefix of `id` that starts one id in `store`. It keeps at
/// least eight hex digits of the trailing hex run when that run is long
/// enough. `local:0123abcd…` keeps `local:` and then eight hex digits. A
/// plain hex id takes eight digits. A shorter id is printed whole.
/// `ljos forget` accepts the result.
#[must_use]
pub fn shown_prefix(id: &str, store: &[&str]) -> String {
    let id = id.trim();
    if id.is_empty() {
        return String::new();
    }
    let width = id.chars().count();
    let mut len = prefix_floor(id).min(width);
    while len < width {
        let prefix = prefix_of(id, len);
        if !prefix_shared(prefix, id, store) {
            return prefix.to_string();
        }
        len += 1;
    }
    id.to_string()
}

/// Characters until the prefix holds eight hex digits of the trailing hex
/// run. The run is the hex digits at the end of `id`. No such run: eight
/// characters, or the whole id when it is shorter.
fn prefix_floor(id: &str) -> usize {
    let chars: Vec<char> = id.chars().collect();
    let mut tail = chars.len();
    while tail > 0 && chars[tail - 1].is_ascii_hexdigit() {
        tail -= 1;
    }
    let hex = chars.len() - tail;
    if hex == 0 {
        return chars.len().min(8);
    }
    tail + hex.min(8)
}

/// True when some id in `store` other than `id` starts with `prefix`.
fn prefix_shared(prefix: &str, id: &str, store: &[&str]) -> bool {
    store
        .iter()
        .map(|other| other.trim())
        .any(|other| !other.is_empty() && other != id && other.starts_with(prefix))
}

/// One claim: a short head, the text under it, then an optional foot.
/// `indent` is the head's left margin. The text and the foot sit two
/// columns further in.
#[must_use]
pub fn claim_block(head: &str, text: &str, foot: &str, indent: usize, width: Width) -> String {
    let cols = width.terminal().unwrap_or(COLS);
    let pad = " ".repeat(indent.min(cols.saturating_sub(8)));
    let mut out = wrap_for(&format!("{pad}{head}"), width);
    let text = text.trim();
    if !text.is_empty() {
        let body = wrap_hang_for(text, width, &format!("{pad}  "), &format!("{pad}  "));
        out.push('\n');
        out.push_str(&body);
    }
    let foot = foot.trim();
    if !foot.is_empty() {
        let meta = wrap_hang_for(foot, width, &format!("{pad}  "), &format!("{pad}  "));
        out.push('\n');
        out.push_str(&meta);
    }
    out
}

/// `Title  shown N of M` and an optional note, wrapped to `width`.
#[must_use]
pub fn count_line(title: &str, shown: usize, total: usize, note: &str, width: Width) -> String {
    let note = note.trim();
    let line = if note.is_empty() {
        format!("{title}  shown {shown} of {total}")
    } else {
        format!("{title}  shown {shown} of {total}, {note}")
    };
    wrap_for(&line, width)
}

/// The hook's pack header. One line at [`COLS`] for the counts a prompt shows.
#[must_use]
pub fn remembered_head(shown: usize, matched: usize) -> String {
    head("Remembered", shown, matched, "fused order", shown < matched)
}

/// The hook's header for memories about a failed command.
#[must_use]
pub fn failure_head(shown: usize, matched: usize) -> String {
    head(
        "Remembered about this failure",
        shown,
        matched,
        "",
        shown < matched,
    )
}

fn head(title: &str, shown: usize, matched: usize, tail: &str, more: bool) -> String {
    let mut line = format!("{title}, shown {shown} of {matched}");
    if !tail.is_empty() {
        line.push_str(", ");
        line.push_str(tail);
    }
    if more {
        line.push_str(", and more remain, so run `ljos search`.");
    } else {
        line.push_str(", so run `ljos search`.");
    }
    wrap_for(&line, crate::HOOK_WIDTH)
}

/// One search hit a person reads. The id is the short prefix.
pub struct SearchRow<'a> {
    /// Kind and origin, as recall names them.
    pub label: &'a str,
    /// `today`, `5 months ago`, or empty.
    pub age: &'a str,
    /// Another seat, when the hit is not this seat's.
    pub from: Option<&'a str>,
    /// The stored sentence.
    pub text: &'a str,
    /// Ranker number. The page does not print it. A meaning score and a
    /// word score use different scales, and a meaning score does not order
    /// the rows. `--json` keeps the number.
    pub score: f64,
    /// Scorers that named the hit, and how many ran.
    pub ballots: Option<(u32, u32)>,
    /// Full id. The page prints a prefix that names this row alone.
    pub id: Option<&'a str>,
    /// Ticket the memory was filed on, when it has one.
    pub ticket: Option<&'a str>,
    /// Place on this page. 1 is the first row.
    pub place: usize,
    /// Kept on this machine, not in the pack.
    pub local: bool,
}

/// A search page: the rows after the limit cut, and how many matched.
pub struct SearchPage<'a> {
    pub rows: &'a [SearchRow<'a>],
    /// Rows printed.
    pub shown: usize,
    /// Rows that matched before the limit cut.
    pub matched: usize,
    /// The pack returned a full page, so more may exist past `matched`.
    pub capped: bool,
    /// Optional line above the count, before the rows.
    pub top_hint: Option<&'a str>,
    /// `--explain`: the order paragraph, instead of the one legend line.
    pub explain: bool,
    /// The query, for the command that lists the rest.
    pub query: &'a str,
    /// The paragraph `--explain` prints. Ignored when `explain` is false.
    pub reading: &'a str,
    /// A meaning search whose tracker page reordered the rows. Closer
    /// rows come first, and among equally close rows this seat's rows
    /// come first. A word ranking whose tracker page reordered leaves
    /// this false, and the line says the first row is the closest match.
    /// `--as-of` and a source filter print another line: this seat's rows
    /// come first, because those pages skip the tracker merge.
    pub seat_ahead: bool,
    /// The tracker merge ran and did not reorder the page, so the legend
    /// says this seat's rows come first.
    pub seat_kept: bool,
    /// Ids the printed prefix is unique among. Empty means the rows on
    /// this page.
    pub store: &'a [&'a str],
    /// The destination's terminal width, or `None` for the fixed layout.
    pub width: Width,
}

/// The human search page.
#[must_use]
pub fn search_page(page: &SearchPage<'_>) -> String {
    search_page_with_flags(page, &[])
}

/// `--as-of` and the source filters skip the tracker merge, so the page
/// keeps this seat's rows first.
pub(crate) fn kept_seat_page(flags: &[String]) -> bool {
    flags.iter().any(|flag| {
        matches!(
            flag.as_str(),
            "--as-of" | "--source-machine" | "--source-seat" | "--import-id"
        )
    })
}

/// The one line under the count.
pub(crate) fn search_legend(seat_ahead: bool, kept_seat: bool) -> &'static str {
    if kept_seat {
        "This seat's rows come first."
    } else if seat_ahead {
        "Closer rows come first. Among equally close rows, this seat's rows come first."
    } else {
        "The first row is the closest match."
    }
}

/// [`search_page`] with active filter flags included in the command that
/// requests more rows.
#[must_use]
pub fn search_page_with_flags(page: &SearchPage<'_>, extra_flags: &[String]) -> String {
    if page.rows.is_empty() {
        return nothing_matched_page(page.query, page.width);
    }
    let mut out = String::new();
    if let Some(hint) = page.top_hint.filter(|line| !line.trim().is_empty()) {
        out.push_str(hint.trim_end());
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str(&shown_line(page, extra_flags));
    out.push('\n');
    if page.explain {
        let reading = page.reading.trim();
        if !reading.is_empty() {
            out.push_str(&wrap_for(reading, page.width));
            out.push('\n');
        }
    } else {
        let legend = search_legend(
            page.seat_ahead,
            page.seat_kept || kept_seat_page(extra_flags),
        );
        out.push_str(&wrap_for(legend, page.width));
        out.push('\n');
    }
    out.push('\n');
    let page_ids: Vec<&str> = page.rows.iter().filter_map(|row| row.id).collect();
    let store = if page.store.is_empty() {
        page_ids.as_slice()
    } else {
        page.store
    };
    for row in page.rows {
        // A ticket id is what `ljos recall` takes. A cut of `Software-6mrw`
        // is not that id.
        let id_label = if row.label == "ticket" {
            row.id.unwrap_or("").to_string()
        } else {
            shown_prefix(row.id.unwrap_or(""), store)
        };
        out.push_str(&search_row(row, &id_label, page.width));
        out.push_str("\n\n");
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

fn shown_line(page: &SearchPage<'_>, extra_flags: &[String]) -> String {
    let shown = page.shown;
    let matched = page.matched.max(shown);
    let limit = if shown < matched {
        next_limit(matched, page.capped)
    } else if page.capped && shown > 0 {
        shown.saturating_mul(2).max(shown + 1)
    } else {
        return format!("shown {shown} of {matched}.");
    };
    let cmd = search_more_command(extra_flags, page.query, limit);
    let cmd_span = if cmd.contains('`') {
        cmd.clone()
    } else {
        format!("`{cmd}`")
    };
    let one = if page.capped {
        format!("shown {shown} of {matched}. Run {cmd_span} to see more.")
    } else {
        format!("shown {shown} of {matched}. Run {cmd_span} to see all {matched}.")
    };
    if fits_for(&one, page.width) {
        return one;
    }
    let lead = if page.capped {
        format!("shown {shown} of {matched}. To see more, run:")
    } else {
        format!("shown {shown} of {matched}. To see all {matched}, run:")
    };
    format!("{}\n{cmd_span}", wrap_for(&lead, page.width))
}

fn next_limit(matched: usize, capped: bool) -> usize {
    if capped {
        matched.saturating_mul(2).max(matched + 1)
    } else {
        matched
    }
}

/// One sentence when a search matched nothing and the store already holds
/// something. A shorter query is named when [`crate::word_rank::shorter_search`]
/// has one. The command is plain text, not a code span.
#[must_use]
pub fn nothing_matched_line(query: &str) -> String {
    let query = query.trim();
    let shown = crate::word_rank::quote_query(query);
    match crate::word_rank::shorter_search(query) {
        Some(cmd) => format!("Nothing matched {shown}. Try a shorter query, such as: {cmd}"),
        None => format!("Nothing matched {shown}."),
    }
}

/// [`nothing_matched_line`] for a terminal. The suggested command is not
/// wrapped. When the sentence fits, the command stays on that line. When
/// it does not, the command is the next line.
#[must_use]
pub fn nothing_matched_page(query: &str, width: Width) -> String {
    let query = query.trim();
    let shown = crate::word_rank::quote_query(query);
    let head = format!("Nothing matched {shown}.");
    match crate::word_rank::shorter_search(query) {
        Some(cmd) => {
            let prose = format!("{head} Try a shorter query, such as:");
            plain_command_page(&prose, Some(&cmd), width)
        }
        None => plain_command_page(&head, None, width),
    }
}

/// The page when a relevance floor removed every row. The hint names
/// `--min-score 0`. It stays whole, on the next line when the sentence
/// does not fit.
#[must_use]
pub fn no_relevant_page(query: &str, width: Width) -> String {
    let query = query.trim();
    let shown = crate::word_rank::quote_query(query);
    let head = format!("No relevant matches for {shown}.");
    let hint = "Pass --min-score 0 to see every row.";
    let one = format!("{head} {hint}");
    if fits_for(&one, width) {
        return ended(&one);
    }
    let mut out = wrap_for(&head, width);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(hint);
    out.push('\n');
    out
}

/// A search before anything has been stored. A shorter query would miss
/// too, so the sentence names the command that stores a lesson. The query
/// is not echoed into that command: a search term is not a lesson, so the
/// command carries the placeholder `LESSON`. The command is plain text.
#[must_use]
pub fn empty_store_line(query: &str) -> String {
    let shown = crate::word_rank::quote_query(query.trim());
    format!(
        "{} {}",
        empty_store_prose(&shown),
        store_lesson_command(query)
    )
}

/// [`empty_store_line`] for a terminal. The command is not wrapped.
#[must_use]
pub fn empty_store_page(query: &str, width: Width) -> String {
    let shown = crate::word_rank::quote_query(query.trim());
    let cmd = store_lesson_command(query);
    plain_command_page(&empty_store_prose(&shown), Some(&cmd), width)
}

/// The sentences before the command of an empty-store search.
#[must_use]
pub fn empty_store_prose(shown: &str) -> String {
    format!(
        "Nothing matched {shown}. A shorter search would miss too. Try storing a lesson in your own words, such as:"
    )
}

/// `ljos remember` with the placeholder `LESSON`, whatever was searched.
#[must_use]
pub fn store_lesson_command(_query: &str) -> String {
    "ljos remember \"LESSON\"".to_string()
}

/// Prose stays within [`COLS`]. `cmd`, when set, is not wrapped. It stays
/// on the prose line when the whole sentence fits, and is the next line
/// when it does not.
fn plain_command_page(prose: &str, cmd: Option<&str>, width: Width) -> String {
    let Some(cmd) = cmd else {
        return ended(&wrap_for(prose, width));
    };
    let one = format!("{prose} {cmd}");
    if fits_for(&one, width) {
        return ended(&one);
    }
    let mut out = wrap_for(prose, width);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(cmd);
    out.push('\n');
    out
}

fn ended(text: &str) -> String {
    let mut out = text.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn posix_arg(word: &str) -> String {
    if !word.is_empty()
        && !word.starts_with('-')
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':'))
    {
        return word.to_string();
    }
    if !word.is_empty()
        && !word.chars().any(|ch| {
            ch.is_control()
                || matches!(
                    ch,
                    '"' | '\\'
                        | '$'
                        | '`'
                        | '!'
                        | '\''
                        | '*'
                        | '?'
                        | '['
                        | ']'
                        | '('
                        | ')'
                        | '{'
                        | '}'
                        | '&'
                        | '|'
                        | ';'
                        | '<'
                        | '>'
                        | '#'
                        | '~'
                )
        })
    {
        return format!("\"{word}\"");
    }
    if word.chars().any(char::is_control) {
        let mut out = String::from("$'");
        for ch in word.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '\'' => out.push_str("\\'"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('\'');
        return out;
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn search_more_command(extra_flags: &[String], query: &str, limit: usize) -> String {
    let mut parts = vec!["ljos".to_string(), "search".to_string()];
    parts.extend(extra_flags.iter().map(|token| {
        if token.starts_with('-')
            && token
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        {
            token.clone()
        } else {
            posix_arg(token)
        }
    }));
    let query = query.trim();
    if query.is_empty() {
        parts.push("-n".to_string());
        parts.push(limit.to_string());
    } else if query.starts_with('-') {
        parts.push("-n".to_string());
        parts.push(limit.to_string());
        parts.push("--".to_string());
        parts.push(posix_arg(query));
    } else {
        parts.push(posix_arg(query));
        parts.push("-n".to_string());
        parts.push(limit.to_string());
    }
    parts.join(" ")
}

fn search_row(row: &SearchRow<'_>, id_label: &str, width: Width) -> String {
    let ticket = row.ticket.filter(|ticket| !ticket.is_empty());
    let mut head = if row.label == "ticket" {
        match ticket {
            Some(id) => format!("ticket {id}"),
            None => row.label.to_string(),
        }
    } else {
        row.label.to_string()
    };
    if !row.age.is_empty() {
        head.push_str(", ");
        head.push_str(row.age);
    }
    if let Some(seat) = row.from.filter(|seat| !seat.is_empty()) {
        head.push_str(", from ");
        head.push_str(seat);
    }
    if row.label != "ticket" {
        if let Some(id) = ticket {
            head.push_str(", ticket ");
            head.push_str(id);
        }
    }
    // Place is the order a person sees. The ranker number is not that
    // order on a meaning page, and a word score is a different scale.
    let mut foot = format!("place {}", row.place.max(1));
    if row.local {
        foot.push_str(", local, not in the pack");
    } else if let Some((hit, of)) = row.ballots {
        foot.push_str(&format!(", {hit} of {of} checks"));
    }
    if !id_label.is_empty() {
        foot.push_str(", id ");
        foot.push_str(id_label);
    }
    claim_block(&head, row.text, &foot, 0, width)
}

enum ReadyPiece {
    Row(ReadyRow),
    Loose(String),
}

/// The last line of a short ready page. It names the flags that show more
/// tickets or narrow the page.
const READY_HINT: &str =
    "See more with `--limit` or `--all`. Narrow with `-p`, `--unclaimed` or `--mine`.";

/// What an empty ready page says when the list was not narrowed to free tickets.
const READY_EMPTY: &str = "no open ticket is free of an open blocker, so run `ljos file TITLE`.";

/// What an empty ready page says when `--unclaimed` kept nobody's tickets.
const READY_EMPTY_UNCLAIMED: &str =
    "no unclaimed ready ticket, so run `ljos ready` or `ljos file TITLE`.";

/// The ready page at `width`: `vissue ready` rows, relaid so a padded id
/// does not push the title out. `limit` is how many tickets to print.
/// `None` prints every row. The header is `ready  shown X of Y`. A limited
/// page ends with [`READY_HINT`] only when more rows are available.
/// JSON stays with the caller.
#[must_use]
pub fn ready_page(raw: &str, limit: Option<usize>, width: Width) -> String {
    ready_page_with(raw, limit, width, false)
}

/// The ready page of tickets nobody holds.
///
/// The rows and the count are the caller's. An empty page names `ljos ready`
/// and `ljos file` instead of only `ljos file`.
#[must_use]
pub fn ready_page_unclaimed(raw: &str, limit: Option<usize>, width: Width) -> String {
    ready_page_with(raw, limit, width, true)
}

fn ready_page_with(raw: &str, limit: Option<usize>, width: Width, unclaimed: bool) -> String {
    let raw = strip_ansi(raw);
    let mut pieces = Vec::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(row) = parse_ready(line) {
            pieces.push(ReadyPiece::Row(row));
        } else {
            pieces.push(ReadyPiece::Loose(line.to_string()));
        }
    }
    let total = pieces.len();
    let take = limit.unwrap_or(total).min(total);
    let mut out = count_line("ready", take, total, "", width);
    out.push('\n');
    let wrap_line = |line: &str| wrap_for(line, width);
    if total == 0 {
        let line = if unclaimed {
            READY_EMPTY_UNCLAIMED
        } else {
            READY_EMPTY
        };
        out.push_str(&wrap_line(line));
        out.push('\n');
        return out;
    }
    out.push_str(&wrap_line(
        "open and not waiting on an open ticket, so run `ljos show ID`.",
    ));
    out.push('\n');
    for piece in pieces.into_iter().take(take) {
        out.push('\n');
        match piece {
            ReadyPiece::Row(row) => {
                out.push_str(&ready_row(&row, width));
                out.push('\n');
            }
            ReadyPiece::Loose(line) => {
                out.push_str(&wrap_line(&line));
                out.push('\n');
            }
        }
    }
    if take < total {
        out.push_str(&wrap_line(READY_HINT));
        out.push('\n');
    }
    out
}

struct ReadyRow {
    id: String,
    state: String,
    priority: String,
    title: String,
    claim: String,
}

fn parse_ready(line: &str) -> Option<ReadyRow> {
    let line = line.trim_end();
    // The id, state and priority are ASCII columns. The title may hold
    // any letter, so the rest of the line is not required to be ASCII.
    // A line that ends on the priority has a blank title. Trailing spaces
    // were already removed, so that line is 37 columns.
    if line.len() < 37
        || !line
            .as_bytes()
            .get(..37)
            .is_some_and(|prefix| prefix.is_ascii())
    {
        return None;
    }
    let id = line.get(..22)?.trim();
    if id.is_empty() || line.as_bytes().get(22) != Some(&b' ') {
        return None;
    }
    let state = line.get(23..32)?.trim();
    if state.is_empty() || line.as_bytes().get(32) != Some(&b' ') {
        return None;
    }
    let mark = line.get(33..37)?;
    if !mark.starts_with("[#") || !mark.ends_with(']') {
        return None;
    }
    let priority = mark[2..3].to_string();
    let rest = line
        .get(37..)
        .unwrap_or("")
        .strip_prefix("  ")
        .unwrap_or("");
    let (title, claim) = split_claim(rest);
    Some(ReadyRow {
        id: id.to_string(),
        state: state.to_string(),
        priority,
        title: title.to_string(),
        claim: claim.to_string(),
    })
}

fn split_claim(rest: &str) -> (&str, &str) {
    if let Some(index) = rest.rfind("  (claimed ") {
        let (title, claim) = rest.split_at(index);
        let claim = claim.trim().trim_start_matches('(').trim_end_matches(')');
        return (title.trim(), claim);
    }
    (rest.trim(), "")
}

fn ready_row(row: &ReadyRow, width: Width) -> String {
    let head = format!("{}  {}  [#{}]", row.id, row.state, row.priority);
    let mut out = line_with_title_for(&format!("{head}  "), &row.title, width);
    if !row.claim.is_empty() {
        out.push('\n');
        out.push_str(&wrap_hang_for(&row.claim, width, "  ", "  "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_at_eighty_columns_names_the_title_and_the_count() {
        let _env_read = crate::test_env_read_lock();
        let kiln = format!(
            "{:<22} {:<9} [#{}]  {}",
            "ufuv-kiln", "TODO", "B", "Kiln damper schedule"
        );
        let attn = format!(
            "{:<22} {:<9} [#{}]  {}  (claimed 3d by ada)",
            "ufuv-attn", "STARTED", "A", "MultiHeadAttention and LayerNorm"
        );
        let raw = format!("{kiln}\n{attn}\n");
        let text = ready_page(&raw, None, Width::FIXED);
        assert!(text.contains("ready  shown 2 of 2"), "{text}");
        assert!(text.contains("so run `ljos show ID`."), "{text}");
        assert!(
            text.contains("ufuv-kiln  TODO  [#B]  Kiln damper schedule"),
            "{text}"
        );
        assert!(text.contains("claimed 3d by ada"), "{text}");
        let limited = ready_page(&raw, Some(20), Width::FIXED);
        assert!(!limited.contains(READY_HINT), "{limited}");
        assert!(
            text.lines().all(|line| line.chars().count() <= COLS),
            "{text}"
        );
        assert!(!text.contains('\u{1b}'));
        let colored =
            "\u{1b}[31mufuv-kiln              TODO      [#B]  Kiln damper schedule\u{1b}[0m\n";
        let plain = ready_page(colored, None, Width::FIXED);
        assert!(!plain.contains('\u{1b}'), "{plain}");
        assert!(plain.contains("Kiln damper schedule"), "{plain}");
    }

    #[test]
    fn ready_tty_keeps_zwj_cluster_together() {
        let _env_read = crate::test_env_read_lock();
        let raw = format!(
            "{:<22} {:<9} [#{}]  {}\n",
            "demo-uqy6",
            "STARTED",
            "C",
            "⚠️ 👨‍👩‍👧 👍🏽 1️⃣ 你好 世界 https://example.com/a/very/long/path/here"
        );
        let text = ready_page(&raw, None, Width::columns(30));
        assert!(!text.contains("👨‍👩\\\n"), "{text}");
        assert!(!text.contains("\u{200d}\n"), "{text}");
    }

    #[test]
    fn ready_tty_with_prefix_at_or_past_cols_falls_back() {
        let _env_read = crate::test_env_read_lock();
        let raw = format!(
            "{:<22} {:<9} [#{}]  {}\n",
            "demo-uqy6", "STARTED", "C", "This title wraps"
        );
        let text = ready_page(&raw, None, Width::columns(20));
        assert!(text.contains("demo-uqy6  STARTED"), "{text}");
        assert!(!text.contains("                          "), "{text}");
        assert!(!text.contains("\\\n"), "{text}");
    }

    #[test]
    fn ready_tty_empty_title_shows_no_title() {
        let _env_read = crate::test_env_read_lock();
        let raw = format!("{:<22} {:<9} [#{}]  \n", "demo-uqy6", "STARTED", "C");
        let text = ready_page(&raw, None, Width::columns(40));
        assert!(text.contains("(no title)"), "{text}");
    }

    #[test]
    fn ready_tty_loose_lines_keep_backticks_and_urls_whole() {
        let _env_read = crate::test_env_read_lock();
        let raw = "open and not waiting on an open ticket, so run `ljos show ID`.\nhttps://example.com/a/very/long/path\n";
        let text = ready_page(raw, Some(2), Width::columns(28));
        assert!(!text.contains("`ljos show\n ID`"), "{text}");
        assert!(
            !text.contains("https://example.com/a/very/\nlong/path"),
            "{text}"
        );
    }

    #[test]
    fn a_short_ready_page_names_how_to_see_more_or_narrow() {
        let _env_read = crate::test_env_read_lock();
        let mut raw = String::new();
        for n in 0..3 {
            raw.push_str(&format!(
                "{:<22} {:<9} [#{}]  ticket {n}\n",
                format!("demo-{n:04}"),
                "TODO",
                "B"
            ));
        }
        let text = ready_page(&raw, Some(2), Width::FIXED);
        assert!(text.contains("ready  shown 2 of 3"), "{text}");
        assert!(text.contains("demo-0000"), "{text}");
        assert!(text.contains("demo-0001"), "{text}");
        assert!(!text.contains("demo-0002"), "{text}");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("ready  shown 2 of 3"));
        let hint = lines.last().unwrap_or("");
        assert_eq!(hint, READY_HINT, "{text}");
        assert!(hint.chars().count() <= COLS, "{hint}");
        assert!(hint.contains("`--limit`"), "{hint}");
        assert!(hint.contains("`--all`"), "{hint}");
        assert!(hint.contains("`-p`"), "{hint}");
        assert!(hint.contains("`--mine`"), "{hint}");
        assert_eq!(text.matches(READY_HINT).count(), 1, "{text}");
        assert!(text.trim_end().ends_with(READY_HINT), "{text}");
        let all = ready_page(&raw, None, Width::FIXED);
        assert!(all.starts_with("ready  shown 3 of 3\n"), "{all}");
        assert!(!all.contains(READY_HINT), "{all}");
        assert!(
            all.lines().all(|line| line.chars().count() <= COLS),
            "{all}"
        );
    }

    /// Headings taken from tickets whose titles used to leave the line.
    /// The first is an org heading whose title is everything after the
    /// priority and before the tag. A blank title is named. A letter
    /// outside ASCII stays one column.
    #[test]
    fn a_long_title_stays_on_the_ready_line() {
        let _env_read = crate::test_env_read_lock();
        let shapes = [
            (
                "ljos-633g",
                "TODO",
                "A",
                "guard: tmux by full path, renamed binary, -L or -S bypasses send-keys checks",
            ),
            (
                "ljos-tile",
                "STARTED",
                "A",
                "Glaze the tile after reading https://kiln.example/logs/2026/november/reykjavik/damper-and-thermocouple-readings/line-4/workshop-north/session-that-is-one-long-url",
            ),
            ("ljos-blank", "TODO", "C", ""),
            (
                "ljos-ice",
                "TODO",
                "B",
                "Þéttingin í ofninum í Reykjavík er gömul og þarf nýja þéttingu áður en morguneldurinn kviknar í verkstæðinu",
            ),
        ];
        let mut raw = String::new();
        for (id, state, priority, title) in shapes {
            raw.push_str(&format!("{id:<22} {state:<9} [#{priority}]  {title}\n"));
        }
        let text = ready_page(&raw, None, Width::FIXED);
        assert!(text.contains("ready  shown 4 of 4"), "{text}");
        for (id, state, priority, title) in shapes {
            let lead = format!("{id}  {state}  [#{priority}]  ");
            let want = line_with_title(&lead, title, COLS);
            let line = text
                .lines()
                .find(|line| line.starts_with(id))
                .unwrap_or_else(|| panic!("no ticket line for {id}\n{text}"));
            assert_eq!(line, want, "{text}");
            assert!(line.chars().count() <= COLS, "{line}");
            assert!(
                line.contains(priority) && !line.ends_with(&format!("[#{priority}]")),
                "the ticket line ends at the priority: {line}"
            );
        }
        assert!(
            !text.lines().any(|line| line.starts_with("  guard:")),
            "{text}"
        );
        assert!(
            text.lines()
                .any(|line| line.starts_with("ljos-blank") && line.ends_with(NO_TITLE)),
            "{text}"
        );
    }

    #[test]
    fn wrap_keeps_every_line_inside_eighty_columns() {
        let _env_read = crate::test_env_read_lock();
        let long = "Score is how the scorers ranked this query. The fraction is how many of them named the hit. Neither is whether the claim is true.";
        let wrapped = wrap(long, COLS);
        assert!(wrapped.lines().all(|line| line.chars().count() <= COLS));
        assert!(wrapped.lines().count() > 1);
        let url = "https://kiln.example/logs/2026/november/reykjavik/damper-and-thermocouple-readings/line-4";
        let broken = wrap(url, COLS);
        assert!(broken.lines().all(|line| line.chars().count() <= COLS));
        assert!(
            broken
                .lines()
                .all(|line| !line.contains("read\n") && !line.ends_with("read")),
            "{broken}"
        );
        assert!(broken.contains("readings/"), "{broken}");
        assert!(!broken.contains("read\nings"), "{broken}");
        let solid = "SupercalifragilisticexpialidociousKilnDamperReadingThatExceedsEightyColumnsWithoutABreak";
        let cut = wrap(solid, 20);
        assert!(cut.contains('\\'), "{cut}");
        assert!(cut.lines().all(|line| line.chars().count() <= 20), "{cut}");
    }

    #[test]
    fn a_search_page_is_one_legend_line_and_does_not_print_the_score() {
        let _env_read = crate::test_env_read_lock();
        let row = |place: usize, score: f64, id: &'static str| SearchRow {
            label: "lesson",
            age: "today",
            from: None,
            text: "The damper sticks.",
            score,
            ballots: Some((2, 3)),
            id: Some(id),
            ticket: None,
            place,
            local: false,
        };
        let rows = [row(1, 68.0, "idkiln01"), row(2, 101.0, "idkiln02")];
        let reading = "Closer rows come first. Among equally close rows, this seat's rows come first. A score from 0 to 100 is how well the sentence matched.";
        let page = |explain: bool, seat_ahead: bool| SearchPage {
            rows: &rows,
            shown: 2,
            matched: 2,
            capped: false,
            top_hint: None,
            explain,
            query: "kiln",
            reading,
            seat_ahead,
            seat_kept: false,
            store: &[],
            width: Width::FIXED,
        };
        let mut kept_page = page(false, true);
        kept_page.seat_kept = true;
        let kept = search_page(&kept_page);
        assert_eq!(kept.lines().nth(1), Some("This seat's rows come first."));
        let mut word_kept = page(false, false);
        word_kept.seat_kept = true;
        let word_kept = search_page(&word_kept);
        assert_eq!(
            word_kept.lines().nth(1),
            Some("This seat's rows come first.")
        );
        let meaning = search_page(&page(false, true));
        assert_eq!(
            meaning.lines().nth(1),
            Some("Closer rows come first. Among equally close rows, this seat's rows come first.")
        );
        let dated = search_page_with_flags(
            &page(false, true),
            &["--as-of".to_string(), "2026-01-01".to_string()],
        );
        assert_eq!(dated.lines().nth(1), Some("This seat's rows come first."));
        let sourced = search_page_with_flags(
            &page(false, false),
            &["--import-id".to_string(), "abc".to_string()],
        );
        assert_eq!(sourced.lines().nth(1), Some("This seat's rows come first."));
        assert!(
            !meaning.contains("68.00") && !meaning.contains("101.00"),
            "{meaning}"
        );
        assert!(meaning.contains("place 1, 2 of 3 checks"), "{meaning}");
        assert!(meaning.contains("place 2, 2 of 3 checks"), "{meaning}");
        let words = search_page(&page(false, false));
        assert_eq!(
            words.lines().nth(1),
            Some("The first row is the closest match.")
        );
        assert!(
            !words.contains("68.00") && !words.contains("101.00"),
            "{words}"
        );
        let explained = search_page(&page(true, true));
        assert!(explained.contains("0 to 100"), "{explained}");
        assert!(!explained.contains("68.00"), "{explained}");
        for page in [&meaning, &words, &explained] {
            assert!(
                page.lines().all(|line| line.chars().count() <= COLS),
                "{page}"
            );
        }
    }

    #[test]
    fn a_capped_search_page_names_a_runnable_command_without_wrapping_it() {
        let _env_read = crate::test_env_read_lock();
        let row = SearchRow {
            label: "lesson",
            age: "today",
            from: None,
            text: "The damper sticks.",
            score: 68.0,
            ballots: None,
            id: Some("idkiln01"),
            ticket: None,
            place: 1,
            local: false,
        };
        let rows = [row];
        let page = SearchPage {
            rows: &rows,
            shown: 1,
            matched: 19,
            capped: true,
            top_hint: None,
            explain: false,
            query: "kiln",
            reading: "",
            seat_ahead: false,
            seat_kept: false,
            store: &[],
            width: Width::FIXED,
        };
        let page_text = search_page(&page);
        let first = page_text.lines().next().unwrap_or("");
        assert_eq!(
            first,
            "shown 1 of 19. Run `ljos search kiln -n 38` to see more."
        );

        let quoted = SearchPage {
            rows: &rows,
            shown: 1,
            matched: 12,
            capped: false,
            top_hint: None,
            explain: false,
            query: "a \"b\" $c",
            reading: "",
            seat_ahead: false,
            seat_kept: false,
            store: &[],
            width: Width::FIXED,
        };
        let quoted_text = search_page(&quoted);
        assert!(
            quoted_text.contains("`ljos search 'a \"b\" $c' -n 12`"),
            "{quoted_text}"
        );
        assert!(
            !quoted_text.contains("next page"),
            "still mentions next page:\n{quoted_text}"
        );

        let dash = SearchPage {
            rows: &rows,
            shown: 1,
            matched: 12,
            capped: false,
            top_hint: None,
            explain: false,
            query: "-flag",
            reading: "",
            seat_ahead: false,
            seat_kept: false,
            store: &[],
            width: Width::FIXED,
        };
        let dash_text = search_page(&dash);
        assert!(
            dash_text.contains("`ljos search -n 12 -- \"-flag\"`"),
            "{dash_text}"
        );

        let filtered = search_page_with_flags(
            &SearchPage {
                rows: &rows,
                shown: 1,
                matched: 12,
                capped: false,
                top_hint: None,
                explain: false,
                query: "",
                reading: "",
                seat_ahead: false,
                seat_kept: false,
                store: &[],
                width: Width::FIXED,
            },
            &["--source-seat".to_string(), "alice".to_string()],
        );
        assert!(
            filtered.contains("`ljos search --source-seat alice -n 12`"),
            "{filtered}"
        );
    }

    #[test]
    fn a_shown_prefix_is_eight_hex_digits_and_unique_in_the_store() {
        let _env_read = crate::test_env_read_lock();
        let shared = format!("45{}", "a".repeat(40));
        let local_a = format!("local:{shared}1111111111111111111111");
        let local_b = format!("local:{shared}2222222222222222222222");
        let local_c = format!("local:45{}3333333333333333333333", "b".repeat(40));
        let plain_a = format!("{}{}", "a".repeat(8), "1".repeat(56));
        let plain_b = format!("{}{}", "a".repeat(8), "2".repeat(56));
        let plain_c = format!("{}{}", "b".repeat(8), "3".repeat(56));
        let ids = [
            local_a.as_str(),
            local_b.as_str(),
            local_c.as_str(),
            plain_a.as_str(),
            plain_b.as_str(),
            plain_c.as_str(),
        ];
        let want = [
            format!("local:{shared}1"),
            format!("local:{shared}2"),
            "local:45bbbbbb".to_string(),
            format!("{}1", "a".repeat(8)),
            format!("{}2", "a".repeat(8)),
            "b".repeat(8),
        ];
        for (id, prefix) in ids.iter().zip(want) {
            let shown = shown_prefix(id, &ids);
            assert_eq!(shown, prefix, "{id}");
            assert!(id.starts_with(&shown));
            let hex = shown
                .chars()
                .rev()
                .take_while(|ch| ch.is_ascii_hexdigit())
                .count();
            assert!(hex >= 8, "{shown}");
            let hits = ids.iter().filter(|other| other.starts_with(&shown)).count();
            assert_eq!(hits, 1, "{shown}");
        }
        assert_eq!(shown_prefix("id-24", &["id-24"]), "id-24");
        assert_eq!(shown_prefix("local:ab", &["local:ab"]), "local:ab");
    }

    #[test]
    fn a_miss_names_a_shorter_query_without_splitting_the_command() {
        let _env_read = crate::test_env_read_lock();
        let short = nothing_matched_page("which fusion", crate::output_wrap::Width::FIXED);
        assert_eq!(
            short,
            "Nothing matched \"which fusion\". Try a shorter query, such as: ljos search fusion\n"
        );
        assert!(
            short.lines().all(|line| line.chars().count() <= COLS),
            "{short}"
        );
        assert!(!short.contains('`'), "{short}");

        let long = nothing_matched_page(
            "usability friction confusing error",
            crate::output_wrap::Width::FIXED,
        );
        assert!(
            long.lines().any(|line| line == "ljos search usability"),
            "{long}"
        );
        assert!(!long.contains('`'), "{long}");
        assert!(
            long.lines()
                .filter(|line| *line != "ljos search usability")
                .all(|line| line.chars().count() <= COLS),
            "{long}"
        );
        let wide = "x".repeat(90);
        let query = format!("note {wide}");
        let page = nothing_matched_page(&query, crate::output_wrap::Width::FIXED);
        let cmd = format!("ljos search {wide}");
        assert!(page.lines().any(|line| line == cmd), "{page}");
        assert!(!page.contains('`'), "{page}");

        assert_eq!(
            nothing_matched_line("usability"),
            "Nothing matched usability."
        );
        assert_eq!(nothing_matched_line("the"), "Nothing matched the.");
        assert_eq!(nothing_matched_line("a\"b"), "Nothing matched this query.");
    }

    #[test]
    fn no_color_strips_ansi_and_a_tty_without_it_keeps_color() {
        let _env = crate::test_env_lock();
        std::env::set_var("NO_COLOR", "1");
        assert!(!color_allowed(true));
        std::env::remove_var("NO_COLOR");
        assert!(color_allowed(true));
        assert!(!color_allowed(false));
        let colored = "\u{1b}[31mKiln\u{1b}[0m";
        assert_eq!(for_reader(colored, false), "Kiln");
        assert_eq!(for_reader(colored, true), colored);
    }

    #[test]
    fn an_empty_unclaimed_page_names_ready_or_file() {
        let _env = crate::test_env_lock();
        let empty = ready_page_unclaimed("", None, Width::FIXED);
        assert!(empty.contains("ready  shown 0 of 0"), "{empty}");
        assert!(
            empty.contains("no unclaimed ready ticket, so run `ljos ready` or `ljos file TITLE`."),
            "{empty}"
        );
        let plain = ready_page("", None, Width::FIXED);
        assert!(
            plain.contains("no open ticket is free of an open blocker, so run `ljos file TITLE`."),
            "{plain}"
        );
        assert!(!plain.contains("no unclaimed ready ticket"), "{plain}");
        assert!(
            !empty.contains("no open ticket is free of an open blocker"),
            "{empty}"
        );
    }
}
