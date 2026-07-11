# Red Letter AI: Project Handoff Document (Session 2)

**To the AI Agent reading this:** You are taking over development on **The Red Letter Project**. You are picking up exactly where the last AI agent left off. The core infrastructure is built, tested, and fully functional end-to-end. Your job is to perform a critical architectural refactor and finalize the UI/deployment.

Read this document carefully to synchronize your context.

---

## 1. Project Overview & Architecture
Red Letter is an autonomous, radically objective AI newspaper. Because web scraping is heavy and LLM synthesis takes time, the project is split into a **Worker-Commander Architecture** to bypass Vercel serverless timeouts.

*   **Project A (The Worker):** `news-aggregator-engine` (GitHub Actions). 
    *   **Role:** Stateless engine that runs headless browsers (Playwright) to scrape major news publishers.
    *   **Logic:** It extracts articles, runs them through `gemini-embedding-2`, and uses Cosine Similarity to form mathematical "Article Clusters". It automatically drops any cluster that only contains articles from a single publisher (requiring cross-verification).
    *   **Output:** It sends the final clusters to the Commander via a Webhook.
*   **Project B (The Commander):** `red_letter` (Next.js).
    *   **Role:** The frontend UI and orchestration layer.
    *   **Logic:** Triggers the worker via GitHub `repository_dispatch`. Receives the webhook, currently runs the `SynthesisEngine` to generate Markdown articles using `gemini-3.1-flash-lite`, and saves the final result to an Appwrite database.

## 2. Current State (What We Just Finished)
The pipeline is **100% operational** locally.
1.  **Worker Fixes:** We fixed a crash in the GitHub Action caused by outdated `ts-node` packages by migrating the worker to `tsx`. We also fixed ESM module resolution for the `@google/genai` SDK in `tsconfig.json`.
2.  **Publisher Expansion:** The Next.js trigger payload (`src/app/api/trigger-worker/route.ts`) now simultaneously scrapes 5 publishers: CNN, BBC News, Al Jazeera, The Guardian, and Reuters.
3.  **Webhook Tunnels:** We successfully bypassed `localtunnel` anti-phishing pages by injecting `Bypass-Tunnel-Reminder: true` into the worker's fetch request. We have since migrated to **Pinggy** for local webhook routing because it is much more stable.
4.  **Database:** The Next.js Commander successfully received 5 multi-source clusters, synthesized them sequentially via Gemini, and stored them in the Appwrite database. 

## 3. The Problem & Immediate Next Steps
Do **not** deviate from these next steps. We discovered a fatal flaw in the architecture that must be fixed before deployment.

### Step 1: The Synthesis Refactor (URGENT)
Currently, the Next.js Commander receives the raw clusters and runs the `SynthesisEngine` inside its `/api/webhooks/worker-results` route. Because the synthesis includes a 4.5s sleep per article to avoid Gemini rate limits, synthesizing 5 articles took exactly 38.1 seconds. 
*   **The Threat:** Vercel has a strict 10-60 second timeout for Serverless Functions. If the worker returns 15 clusters, Next.js will take > 60s and Vercel will kill the webhook, causing total data loss.
*   **Your Task:** Move the `SynthesisEngine` logic out of the Next.js Commander and into the GitHub Action Worker (`news-aggregator-engine`). The Worker should perform the slow LLM Markdown generation itself, and the final webhook payload should just be the finished Markdown articles ready for immediate database insertion by Next.js.

### Step 2: Full UI Integration
Once the backend refactor is complete, move to the frontend UI (`src/app/page.tsx`).
*   **Current State:** The homepage maps the first few real articles to the Hero block, but the rest of the page layout uses hardcoded dummy data (`getDummyArticle`).
*   **Your Task:** Rip out all the dummy data generators. Update the UI logic to exclusively map the real Appwrite articles into the various newspaper blocks (Briefing Stacks, Opinion Columns, Grids, etc.). 

### Step 3: Automation & Deployment
*   Replace the manual `/admin` trigger button with an automated Cron job (e.g., Vercel Cron or a GitHub Actions schedule) to ping the `/api/trigger-worker` route every 6 hours.
*   Deploy the Next.js Commander to Vercel so we no longer have to rely on Pinggy local tunnels for the webhook.

## 4. Environment & Tooling Notes
*   **Worker Repo:** `/Users/activelymac/Documents/GitHub/news-aggregator-engine`
*   **Commander Repo:** `/Users/activelymac/Documents/GitHub/red_letter`
*   **Local Webhook Testing:** We are running `npm run dev` in the Commander, and using a Pinggy tunnel (`ssh -p 443 -R0:localhost:3000 a.pinggy.io -o StrictHostKeyChecking=no`) to route GitHub Action webhooks back to `localhost:3000`. The Pinggy URL is in the Commander's `.env.local` as `NEXT_PUBLIC_APP_URL`.
*   **Auth Secrets:** The trigger uses `GITHUB_PAT`, and the webhook is secured using `WORKER_SECRET_KEY` (sent as a Bearer token).

Good luck, Agent. The pipeline works—now make it robust, beautiful, and autonomous.
