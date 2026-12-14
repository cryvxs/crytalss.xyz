const ALLOWED_ORIGIN = "https://crytalss.xyz";
const LOCAL_PAGE_VIEW_ORIGIN = /^https?:\/\/(?:localhost|127\.0\.0\.1)(?::\d+)?$/;
const MESSAGE_MAX_LENGTH = 1983;
const PAGE_VIEW_ID_TTL_MS = 31_536_000_000;
const RATE_LIMIT_WINDOW_MS = 30_000;
const recentSubmissions = new Map();

function corsHeaders(origin) {
  return {
    "Access-Control-Allow-Origin": origin,
    "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
    "Access-Control-Allow-Headers": "Content-Type, X-Page-View-Id",
    "Access-Control-Max-Age": "86400",
    "Vary": "Origin"
  };
}

function jsonResponse(body, status, origin) {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      ...corsHeaders(origin),
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store"
    }
  });
}

export default {
  async fetch(request, env) {
    const origin = request.headers.get("Origin");
    const isPageViewRoute = new URL(request.url).pathname === "/views";
    const isLocalPageViewOrigin = isPageViewRoute && origin && LOCAL_PAGE_VIEW_ORIGIN.test(origin);
    if (origin !== ALLOWED_ORIGIN && !isLocalPageViewOrigin) {
      return new Response("Forbidden", { status: 403 });
    }

    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: corsHeaders(origin) });
    }
    if (isPageViewRoute) {
      if (request.method !== "GET") {
        return jsonResponse({ error: "Method not allowed" }, 405, origin);
      }
      if (!env.PAGE_VIEW_COUNTER) {
        return jsonResponse({ error: "Page view counter is not configured" }, 503, origin);
      }

      const visitorId = request.headers.get("X-Page-View-Id") || "";
      if (!/^[a-f0-9]{24}$/i.test(visitorId)) {
        return jsonResponse({ error: "Missing or invalid page-view cookie" }, 400, origin);
      }
      const visitorIdHash = await hashVisitorId(visitorId);
      const counterId = env.PAGE_VIEW_COUNTER.idFromName("crytalss.xyz");
      const counter = env.PAGE_VIEW_COUNTER.get(counterId);
      const response = await counter.fetch("https://page-view-counter/increment", {
        method: "POST",
        headers: { "Content-Type": "text/plain" },
        body: visitorIdHash
      });
      if (!response.ok) {
        console.error("Page view counter returned HTTP", response.status);
        return jsonResponse({ error: "Unable to update page views" }, 502, origin);
      }
      return jsonResponse(await response.json(), 200, origin);
    }
    if (request.method !== "POST") {
      return jsonResponse({ error: "Method not allowed" }, 405, origin);
    }

    let submission;
    try {
      submission = await request.json();
    } catch {
      return jsonResponse({ error: "Invalid JSON" }, 400, origin);
    }

    if (typeof submission.website === "string" && submission.website.trim()) {
      return jsonResponse({ ok: true }, 200, origin);
    }

    const message = typeof submission.message === "string" ? submission.message.trim() : "";
    if (!message || message.length > MESSAGE_MAX_LENGTH) {
      return jsonResponse({ error: `Message must be between 1 and ${MESSAGE_MAX_LENGTH} characters` }, 400, origin);
    }

    const clientIp = request.headers.get("CF-Connecting-IP");
    if (!clientIp) {
      return jsonResponse({ error: "Unable to verify request" }, 400, origin);
    }
    const now = Date.now();
    const previousSubmission = recentSubmissions.get(clientIp);
    if (previousSubmission && now - previousSubmission < RATE_LIMIT_WINDOW_MS) {
      return jsonResponse({ error: "Please wait before sending another message" }, 429, origin);
    }
    recentSubmissions.set(clientIp, now);
    for (const [ip, timestamp] of recentSubmissions) {
      if (now - timestamp >= RATE_LIMIT_WINDOW_MS) recentSubmissions.delete(ip);
    }

    if (!env.DISCORD_WEBHOOK_URL) {
      return jsonResponse({ error: "Message service is not configured" }, 503, origin);
    }

    const discordResponse = await fetch(env.DISCORD_WEBHOOK_URL, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        content: `Website message:\n${message}`,
        allowed_mentions: { parse: [] }
      })
    });
    if (!discordResponse.ok) {
      console.error("Discord webhook returned HTTP", discordResponse.status);
      return jsonResponse({ error: "Message delivery failed" }, 502, origin);
    }

    return jsonResponse({ ok: true }, 200, origin);
  }
};

async function hashVisitorId(visitorId) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(visitorId));
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, "0")).join("");
}

export class PageViewCounter {
  constructor(state) {
    this.state = state;
  }

  async fetch(request) {
    if (request.method !== "POST") {
      return new Response("Method not allowed", { status: 405 });
    }
    const visitorIdHash = await request.text();
    if (!/^[a-f0-9]{64}$/i.test(visitorIdHash)) {
      return new Response("Invalid page-view identifier", { status: 400 });
    }

    this.state.storage.sql.exec(
      "CREATE TABLE IF NOT EXISTS page_views (id INTEGER PRIMARY KEY CHECK (id = 1), views INTEGER NOT NULL)"
    );
    this.state.storage.sql.exec(
      "INSERT OR IGNORE INTO page_views (id, views) VALUES (1, 0)"
    );
    this.state.storage.sql.exec(
      "CREATE TABLE IF NOT EXISTS page_view_visitors (visitor_id TEXT PRIMARY KEY, expires_at INTEGER NOT NULL)"
    );
    const now = Date.now();
    this.state.storage.sql.exec(
      "DELETE FROM page_view_visitors WHERE expires_at <= ?",
      now
    );
    this.state.storage.sql.exec(
      "INSERT OR IGNORE INTO page_view_visitors (visitor_id, expires_at) VALUES (?, ?)",
      visitorIdHash,
      now + PAGE_VIEW_ID_TTL_MS
    );
    const isNewVisitor = Number(
      this.state.storage.sql.exec("SELECT changes() AS inserted").one().inserted
    ) === 1;
    if (isNewVisitor) {
      this.state.storage.sql.exec(
        "UPDATE page_views SET views = views + 1 WHERE id = 1"
      );
    }
    const row = this.state.storage.sql
      .exec("SELECT views FROM page_views WHERE id = 1")
      .one();

    return new Response(JSON.stringify({ views: Number(row.views) }), {
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store"
      }
    });
  }
}
