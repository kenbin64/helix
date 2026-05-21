# HELIX

**Holistic Encrypted Ledger of Individual eXperience.**
The life search engine you own forever.

---

## What HELIX is

HELIX is **a personal search engine for your digital life — that also publishes outward and organizes inward.**

Three verbs, one loop:

- **Publish.** Write once. Send to Bluesky, Mastodon, your own RSS, whatever you check. Each destination gets the post in its native shape.
- **Organize.** Every post you send, and every reply that comes back, is appended to *your* ledger on *your* device. Encrypted. Content-addressed. Untraceable to you by design. Nobody else has a copy unless you give them one.
- **Search.** Walk back across everything you ever said and everything anyone ever said back. Type a word. Find the moment. Open the thread. See who replied, where, when, in what mood.

These are not three features. They are one motion seen from three vantages. You push something out, the ledger remembers it, search lets you walk back to it. The same coordinate, observed three ways.

That's the product. Everything else on this page is what falls out of it.

---

## How HELIX Thinks (or: The Car in the Parking Lot)

You're standing in a parking lot. You see a car. From here, the car is a single thing — a shape, a color, a license plate. You don't see the engine. You don't see the pistons. You don't see the spark plugs. The car is **one point** in your view, and that's correct.

Walk closer. Open the hood. Now the engine is the thing. The engine has its own parts — pistons, valves, plugs — and from inside the engine's world, those parts are the whole story. The car has become a *place you are inside of*, not a point you're looking at.

Climb inside a piston. Now the metal alloy is a universe. The crystal structure is the landscape. The car? The car is so far away it isn't even visible anymore.

**That's how HELIX thinks.** Every "thing" in your life is both a point (from outside) and a world (from inside). What you can see depends on where you're standing. Your photos are a single tile on the home screen — until you tap them, and they become a place with their own structure. Your messages are a single tile — until you walk into them, and every conversation becomes its own world, with its own people and patterns and moments.

HELIX doesn't store your life in folders. It doesn't put it in a database. It treats your life as a **landscape you can walk around in**. From far away, your life is a point — you. Step closer, and the years separate. Step closer, and the days. Step closer, and a single morning has its own weather.

You always know where you're standing. You can always step back out. Everything is right where you left it because nothing was ever moved — only addressed from a different distance.

That's the whole idea. The rest of this page is what falls out of that idea.

---

## The Five Pillars

**One payment. One download. One life. Yours.**

### 1. Compose to many — your one post goes everywhere you choose

Write a post once. Check the boxes: Bluesky, Mastodon, your own RSS, your inbox-as-archive. Click publish. Each destination gets the post in its native shape. Replies from every destination come back into one inbox you own. No "primary platform." No platform owns the canonical version — *you do*, on your own device.

### 2. Deplatform-proof identity — they can ban accounts, not you

Your identity is an Ed25519 cryptographic key you hold. Platform accounts are rendering surfaces, not the thing itself. Get banned from Bluesky? Your key still exists, your archive still exists, your follower-key list still exists. Republish through a different surface — same identity, same audience reach, no negotiation with whoever banned you.

### 3. Refunds are mechanically impossible — and that's the feature

HELIX operates no license server, no payment-linked account, no identity-to-purchase mapping. There is no record anywhere connecting your $30 to your installed copy. The architecture that prevents *us* from bricking your copy (we can't — there's nothing to brick from) is the same architecture that prevents refunds.

You pay $30 because the author needs to eat while shipping the next thing. The binary works regardless of whether the payment is ever made, kept, or reversed. **Piracy is tolerated**; we won't pursue you. We charge because we'd like to keep building. That's the entire economic story.

### 4. Authorship anchored to the Bitcoin block chain — for free, forever

Every post you publish through HELIX has its `blake3` content-fingerprint included in the next OpenTimestamps batch, which anchors to the Bitcoin block chain within ~24 hours. **Cost to you: zero.** This is a free, RFC-track service we leverage, not a paid feature.

Years from now, when someone claims they wrote your words first, you don't argue — you produce the timestamped proof. Anchored in the most expensive cryptographic ledger humanity has ever built. By a free protocol. Forever.

### 5. Untraceable addressing — your data has handles that aren't your name

Every entry in your HELIX ledger gets a HUID (HELIX Unique IDentifier) computed from a per-vault salt plus the content fingerprint. From outside your vault, HUIDs are noise — uncorrelatable across users, undecryptable without your key, unlinked to your real identity. From inside your vault, HUIDs are the addresses that make search, sync, and publish work. **The same identifier that makes HELIX functional makes you invisible to bulk surveillance.**

---

## What HELIX actually does

A downloadable app for desktop, mobile, TV, and VR. It does five things, all of them locally on your own hardware:

1. **Ingests your past** — Facebook, Instagram, TikTok, X, YouTube, Gmail, iMessage, WhatsApp, Discord, Reddit, Substack, browser history, camera roll, health data, financial CSVs. Hand it the export the platform is legally required to give you; HELIX absorbs it into your personal ledger.

2. **Searches your life** — every post, every photo, every DM, every video, every receipt — instantly. Lexical search, semantic search ("the recipe Janet sent me in 2019"), geographic, chronological. Powered by an on-device AI that never sends a byte off your hardware.

3. **Syncs across your own devices** — your phone, your laptop, your TV, your VR headset, your spouse's tablet. Direct device-to-device, end-to-end encrypted, no cloud in the middle. Works on your home network when the internet is down.

4. **Publishes anywhere** — write once, deploy to X, Bluesky, Mastodon, LinkedIn, Substack, YouTube, TikTok, Instagram, your own RSS, IPFS. You own the canonical post. Platforms are rendering surfaces.

5. **Protects your family** — four cryptographically-enforced tiers (Cradle / Sapling / Sprout / Adult) that gradually transfer authority from parent to child between birth and 18. Not a policy. Not a promise. Math.

---

## What HELIX actually does

A downloadable app for desktop, mobile, TV, and VR. It does five things, all of them locally on your own hardware:

1. **Ingests your past** — Facebook, Instagram, TikTok, X, YouTube, Gmail, iMessage, WhatsApp, Discord, Reddit, Substack, browser history, camera roll, health data, financial CSVs. Hand it the export the platform is legally required to give you; HELIX absorbs it into your personal ledger.

2. **Searches your life** — every post, every photo, every DM, every video, every receipt — instantly. Lexical search, semantic search ("the recipe Janet sent me in 2019"), geographic, chronological. Powered by an on-device AI that never sends a byte off your hardware.

3. **Syncs across your own devices** — your phone, your laptop, your TV, your VR headset, your spouse's tablet. Direct device-to-device, end-to-end encrypted, no cloud in the middle. Works on your home network when the internet is down.

4. **Publishes anywhere** — write once, deploy to X, Bluesky, Mastodon, LinkedIn, Substack, YouTube, TikTok, Instagram, your own RSS, IPFS. You own the canonical post. Platforms are rendering surfaces.

5. **Protects your family** — four cryptographically-enforced tiers (Cradle / Sapling / Sprout / Adult) that gradually transfer authority from parent to child between birth and 18. Not a policy. Not a promise. Math.

---

## Why no one else has shipped this

The companies with your data make their money from your data. They will never help you take it out.

The companies who could build this (Apple, Google, Microsoft) sell hosting and subscriptions. Building HELIX would destroy their business model.

The startups that tried needed recurring revenue, took venture capital, and turned into subscription services that broke every promise on this page within two years.

HELIX is built by one person who needs the cash for the next project and doesn't need to be your landlord forever. That's the whole reason it can exist.

---

## What we promise we will never do

| We will never | Even if |
|---|---|
| Run a server that touches your content | …a regulator says we should |
| Add a kill switch, license check, or phone-home | …the binary is pirated a million times |
| Collect telemetry without your per-event opt-in | …it would help us "improve the product" |
| Sell, share, or aggregate your data | …it's "anonymized" — there is no honest anonymous |
| Be a single point of failure for your archive | …it would be more convenient |
| Subscribe you to anything | …everyone else does |
| Take it away because you stopped paying | …because you never have to keep paying |
| Take outside investment | …it would accelerate the roadmap |

---

## What you should know up front (the unvarnished version)

- This is **shipped software, not a relationship.** Like a hammer. We do not have a support team. We have a community forum and a Matrix room. If you need a hand-holder, this is not the product for you.
- **There are no refunds.** Not because we're stingy — because the architecture that makes HELIX un-revocable also makes refunds un-executable. See Pillar #3 above.
- The source code is **Apache 2.0 from the first commit**. Audit it. Fork it. Verify the privacy claims yourself. (Not "Apache 2.0 at v1.0" — Apache 2.0 *now*, from the day the repo went public.)
- The **builds are reproducible**. Anyone can compile the source and confirm the binary you downloaded is the binary the source produces. No backdoors. No "trust us".
- If we get hit by a bus, the **dead-man's-switch** transfers maintainership to a trustee group and the **Continuity Fund** keeps security patches flowing for at least three years. After that, the source is yours and the world's.
- HELIX is **not a social network**. We are the opposite of a social network. We are the place your social-network data goes to live forever, beyond their reach.

---

## The one-line pitch

> **They can ban your account. They cannot ban *you*.**

## Three-line pitch

> Your life is a landscape, not a folder. HELIX lets you walk around in it.
> Your identity is a key you hold, not an account they grant. HELIX makes platforms into surfaces.
> Your $30 is a donation to keep me shipping. HELIX works whether you pay or not. That's the point.

---

## Buy it. Own it. Outlive it. Pass it on.

That's HELIX.
