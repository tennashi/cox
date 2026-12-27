// Holds the phone's reading of a line of Markdown: its text in spans,
// code, bold, italics and links, with the web addresses written bare in
// it as links too, ended where crates/cox/src/ui/markdown.rs ends them.

// Inline code, bold, italics, a link with a label, or where a web
// address may start.
const SPAN = /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*\s][^*]*)\*|\[([^\]]+)\]\(([^)\s]+)\)|https?:\/\//g;

// What a web address is written with: ASCII that shows, but what quotes
// or brackets an address in prose.
const OF_ADDRESS = /^(?:(?![<>"'`])[!-~])*/;

// What ends a sentence, or marks its text, right after an address.
const AFTER_ADDRESS = ".,:;!?*_~";

function count(text, char) {
  return text.split(char).length - 1;
}

// Where the web address that starts at `start` of `text`, `scheme` long,
// ends: before a space, or a character that is not ASCII or not taken as
// part of an address in prose, less the punctuation that ends a sentence
// and a closing bracket that has no opening one in the address. It is
// `start` where no address is: after a letter or a digit, or with
// nothing after its scheme.
function addressEnd(text, start, scheme) {
  if (start > 0 && /[A-Za-z0-9]/.test(text[start - 1])) return start;
  let address = OF_ADDRESS.exec(text.slice(start))[0];
  for (;;) {
    const last = address[address.length - 1];
    const cut = AFTER_ADDRESS.includes(last)
      || (last === ")" && count(address, "(") < count(address, ")"))
      || (last === "]" && count(address, "[") < count(address, "]"));
    if (!cut) break;
    address = address.slice(0, -1);
  }
  return address.length > scheme ? start + address.length : start;
}

// The spans of `text`: a string for plain text, `{ code }`, `{ strong }`
// and `{ em }` of spans, `{ web, label }` for a link to a web address,
// and `{ kept, label }` for a link to the chat kept by that number.
function spansOf(text) {
  const spans = [];
  const pattern = new RegExp(SPAN);
  let last = 0;
  for (let match = pattern.exec(text); match; match = pattern.exec(text)) {
    const [whole, code, strong, em, label, target] = match;
    let end = match.index + whole.length;
    let span;
    if (code !== undefined) span = { code };
    else if (strong !== undefined) span = { strong: spansOf(strong) };
    else if (em !== undefined) span = { em: spansOf(em) };
    else if (label === undefined) {
      end = addressEnd(text, match.index, whole.length);
      if (end === match.index) continue;
      const web = text.slice(match.index, end);
      span = { web, label: web };
      pattern.lastIndex = end;
    } else if (/^https?:\/\//.test(target)) span = { web: target, label };
    else if (/^cox:\/\/kept\/\d+$/.test(target)) span = { kept: target.slice("cox://kept/".length), label };
    else span = label;
    if (match.index > last) spans.push(text.slice(last, match.index));
    spans.push(span);
    last = end;
  }
  if (last < text.length) spans.push(text.slice(last));
  return spans;
}

export { spansOf };
