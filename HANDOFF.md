# Red Letter AI: Project Handoff Document (Session 3)

**To the AI Agent reading this:** You are taking over development on **The Red Letter Project**. You are picking up exactly where the last AI agent left off.

Read this document carefully to synchronize your context.

---

## 1. Project Overview & Architecture
Red Letter is an autonomous, radically objective AI newspaper. Because web scraping is heavy and LLM synthesis takes time, the project is split into a **Worker-Commander Architecture**.

*   **Project A (The Worker):** `news-aggregator-engine` (GitHub Actions). 
    *   **Repo:** `/Users/activelymac/Documents/GitHub/news-aggregator-engine`
    *   **Role:** Stateless engine that runs headless browsers to scrape major news publishers, form mathematical "Article Clusters", and synthesize the final Markdown articles using Gemini.
    *   **Output:** It generates the finished articles and either sends them via Webhook to the Commander or pushes them directly.
*   **Project B (The Commander):** `red_letter` (Next.js).
    *   **Repo:** `/Users/activelymac/Documents/GitHub/red_letter` (This is your current workspace)
    *   **Role:** The frontend UI and orchestration layer. Triggering the worker and reading from the Appwrite database.

## 2. Current State (What We Just Finished)
The previous agent was tasked with moving the `SynthesisEngine` (LLM Markdown generation) out of the Next.js Commander and into the GitHub Action Worker (`news-aggregator-engine`) to avoid Vercel serverless timeouts. 

It appears this refactor was partially or fully completed because the Worker is now successfully synthesizing articles.

## 3. The Problem (Immediate Next Step)
During the most recent run of the Gather Pipeline (the Worker), it attempted to upload 7 newly synthesized articles but failed completely with the following error for each article:

> `Error saving [Article Title]: Invalid document structure: Unknown attribute: "sourceUrl"`

### What happened:
The Appwrite database (`articles` collection) strictly defines an attribute called `sources` (an array of strings). During previous runs, the pipeline correctly output a `sources` array. However, after the recent refactor where Synthesis was moved to the Worker, the Worker's output unexpectedly contained the field `"sourceUrl"` (likely a single string) instead of `"sources"`.

**IMPORTANT CONTEXT:** 
We tried to fix this by modifying the Appwrite schema to include `sourceUrl` and updating the Next.js frontend to handle it. However, the user told us to **REVERT** those changes because the `sources` array had worked perfectly for the 10 previous runs. Therefore, the Appwrite schema and Next.js code must remain untouched, and the bug must be fixed at the source.

### Your Task:
1. Navigate to the Worker repository (`/Users/activelymac/Documents/GitHub/news-aggregator-engine`).
2. Inspect the Worker codebase (specifically the newly moved `SynthesisEngine` or LLM prompt).
3. Find out why the LLM or script is generating/sending the `"sourceUrl"` key instead of the `"sources"` array. It might be a hallucinated key in the LLM prompt, or a bug in how the Python/TS worker maps the clustered article data to the final Appwrite payload.
4. Fix the pipeline script so it outputs a valid `sources` array, ensuring the Appwrite upload succeeds.
5. Once the backend is fully working, resume the UI integration for the frontend (replacing dummy data on the homepage with real Appwrite articles).
