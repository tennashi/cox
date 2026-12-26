//! The MCP servers Cox knows how to reach without being told: one table.
//! An entry of `mcp.json` named as one of them, that says neither `url`
//! nor `command`, holds only the human's choices, and is reached as the
//! table says (see [`super::listing::Entry::parse`], its only reader). A
//! server the table does not know is one the human adds, with its address
//! or its command.
//!
//! A row is here because it was seen to work: a remote one registered Cox
//! as a client by itself, or is one whose provider has the human make the
//! client; a local one answered `initialize` when run as written.

/// A server Cox knows.
#[derive(Debug)]
pub(super) struct Preset {
    /// What `mcp.json` lists it by, and the agents know it by.
    pub name: &'static str,
    /// What the settings screen calls it.
    pub title: &'static str,
    /// What it is for, in a word, under its title.
    pub sub: &'static str,
    pub how: How,
}

/// How a server Cox knows is reached.
#[derive(Debug)]
pub(super) enum How {
    /// At this address, authorized with OAuth, as the client it says.
    Remote(&'static str, Client),
    /// By this program, run by the agents with these arguments: a runner
    /// that fetches the server as it runs.
    Local(&'static str, &'static [&'static str]),
}

/// Who Cox is to the authorization server of a server it knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Client {
    /// The client Cox registers itself as.
    Registered,
    /// A client the human makes with the provider, which registers none
    /// by itself: its id is theirs to write.
    TheHumans,
}

const fn remote(
    name: &'static str,
    title: &'static str,
    sub: &'static str,
    url: &'static str,
) -> Preset {
    Preset {
        name,
        title,
        sub,
        how: How::Remote(url, Client::Registered),
    }
}

/// A remote server whose provider has the human make the client.
const fn remote_by_hand(
    name: &'static str,
    title: &'static str,
    sub: &'static str,
    url: &'static str,
) -> Preset {
    Preset {
        name,
        title,
        sub,
        how: How::Remote(url, Client::TheHumans),
    }
}

const fn local(
    name: &'static str,
    title: &'static str,
    sub: &'static str,
    program: &'static str,
    args: &'static [&'static str],
) -> Preset {
    Preset {
        name,
        title,
        sub,
        how: How::Local(program, args),
    }
}

/// Every server Cox knows, in the order the settings screen lists them.
pub(super) static CATALOG: &[Preset] = &[
    remote("notion", "Notion", "Docs", "https://mcp.notion.com/mcp"),
    remote("linear", "Linear", "Issues", "https://mcp.linear.app/mcp"),
    remote_by_hand("slack", "Slack", "Chat", "https://mcp.slack.com/mcp"),
    remote_by_hand(
        "github",
        "GitHub",
        "Code",
        "https://api.githubcopilot.com/mcp/",
    ),
    remote("sentry", "Sentry", "Errors", "https://mcp.sentry.dev/mcp"),
    remote(
        "atlassian",
        "Jira & Confluence",
        "Issues, docs",
        "https://mcp.atlassian.com/v1/mcp",
    ),
    remote("stripe", "Stripe", "Payments", "https://mcp.stripe.com"),
    remote("vercel", "Vercel", "Deploys", "https://mcp.vercel.com"),
    remote(
        "intercom",
        "Intercom",
        "Support",
        "https://mcp.intercom.com/mcp",
    ),
    remote(
        "huggingface",
        "Hugging Face",
        "Models",
        "https://huggingface.co/mcp",
    ),
    remote(
        "context7",
        "Context7",
        "Library docs",
        "https://mcp.context7.com/mcp",
    ),
    remote("neon", "Neon", "Postgres", "https://mcp.neon.tech/mcp"),
    remote(
        "supabase",
        "Supabase",
        "Backend",
        "https://mcp.supabase.com/mcp",
    ),
    remote("canva", "Canva", "Design", "https://mcp.canva.com/mcp"),
    remote("monday", "monday.com", "Work", "https://mcp.monday.com/mcp"),
    remote("paypal", "PayPal", "Payments", "https://mcp.paypal.com/mcp"),
    remote("webflow", "Webflow", "Sites", "https://mcp.webflow.com/mcp"),
    remote(
        "cloudflare",
        "Cloudflare",
        "Infrastructure",
        "https://mcp.cloudflare.com/mcp",
    ),
    remote(
        "honeycomb",
        "Honeycomb",
        "Observability",
        "https://mcp.honeycomb.io/mcp",
    ),
    remote(
        "posthog",
        "PostHog",
        "Analytics",
        "https://mcp.posthog.com/mcp",
    ),
    remote(
        "grafana",
        "Grafana",
        "Dashboards",
        "https://mcp.grafana.com/mcp",
    ),
    remote(
        "granola",
        "Granola",
        "Meetings",
        "https://mcp.granola.ai/mcp",
    ),
    remote("clickup", "ClickUp", "Tasks", "https://mcp.clickup.com/mcp"),
    local(
        "playwright",
        "Playwright",
        "Browser",
        "npx",
        &["-y", "@playwright/mcp@latest"],
    ),
    local(
        "chrome-devtools",
        "Chrome DevTools",
        "Browser",
        "npx",
        &["-y", "chrome-devtools-mcp@latest"],
    ),
    local(
        "memory",
        "Memory",
        "Notes",
        "npx",
        &["-y", "@modelcontextprotocol/server-memory"],
    ),
    local(
        "sequential-thinking",
        "Sequential Thinking",
        "Reasoning",
        "npx",
        &["-y", "@modelcontextprotocol/server-sequential-thinking"],
    ),
    local("fetch", "Fetch", "Web pages", "uvx", &["mcp-server-fetch"]),
    local("git", "Git", "Repositories", "uvx", &["mcp-server-git"]),
    local("time", "Time", "Clock", "uvx", &["mcp-server-time"]),
];

/// The server Cox knows as `name`, if it knows one.
pub(super) fn named(name: &str) -> Option<&'static Preset> {
    CATALOG.iter().find(|preset| preset.name == name)
}
