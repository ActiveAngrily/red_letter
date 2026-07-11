# Red Letter AI - Commander

> A radically objective, autonomous news organization orchestrator.

This repository contains the **Commander** (Frontend) for Red Letter AI. Built with Next.js, it orchestrates a stateless background worker to scrape, mathematically cluster, and synthesize news using LLMs to deliver perfectly unbiased articles.

## Architecture: Commander-Worker Model

Due to serverless execution limits, the project is split into two halves:

1.  **Project A (The Worker):** [`news-aggregator-engine`](https://github.com/ActiveAngrily/news-aggregator-engine) — A stateless Node.js service running on GitHub Actions. It handles all heavy web scraping (Playwright stealth) and mathematical clustering (Gemini embeddings + Cosine Similarity).
2.  **Project B (The Commander):** `red-letter` (This repo) — The Next.js frontend that triggers the worker, receives the clustered data via webhooks, synthesizes the final article using Google Gemini, and saves it to the Appwrite database.

---

## 🚀 Setup & Installation

To run this project locally or deploy it to Vercel, you need to configure several services.

### Prerequisites
- Node.js 18+
- An Appwrite project and database
- A Google Gemini API Key
- A GitHub Personal Access Token (PAT)
- The GitHub repository for the worker (`news-aggregator-engine`)

### 1. Environment Variables

Create a `.env.local` file in the root directory and add the following keys:

```env
# Appwrite Configuration
NEXT_PUBLIC_APPWRITE_ENDPOINT=https://fra.cloud.appwrite.io/v1
NEXT_PUBLIC_APPWRITE_PROJECT=your_project_id
NEXT_PUBLIC_APPWRITE_DATABASE_ID=news_aggregator_db
NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID=articles
APPWRITE_API_KEY=your_appwrite_server_api_key

# Gemini AI
GEMINI_API_KEY=your_gemini_api_key

# GitHub Worker Orchestration
GITHUB_PAT=your_github_personal_access_token
WORKER_SECRET_KEY=a_secure_random_string_to_auth_webhooks
NEXT_PUBLIC_APP_URL=http://localhost:3000 # Use your Ngrok/Vercel URL for actual testing
```

### 2. Setting up the GitHub Actions Worker

To allow this Next.js app to trigger the background scraper, you must set up a GitHub PAT and configure the worker repository.

**Step 2a: Generate a GitHub PAT**
1. Go to your GitHub account settings > Developer settings > Personal access tokens > Tokens (classic).
2. Click **Generate new token (classic)**.
3. Give it a note (e.g., "Red Letter Trigger").
4. Under **Select scopes**, check the `repo` scope (Full control of private repositories).
5. Generate the token and paste it into your `.env.local` as `GITHUB_PAT`.

**Step 2b: Configure the Worker Repository**
1. Ensure the `news-aggregator-engine` repository has a GitHub Action configured to listen for the `repository_dispatch` event with types `["start-gathering"]`.
2. The Action should read the `client_payload` and eventually send a `POST` request back to `NEXT_PUBLIC_APP_URL/api/webhooks/worker-results`.

### 3. Local Development (Ngrok Required)

Because the GitHub Action needs a public URL to send the webhook response back to your local machine, you must use a tunneling service like [Ngrok](https://ngrok.com/).

1. Start your local dev server:
   ```bash
   npm run dev
   ```
2. In a new terminal, start Ngrok on port 3000:
   ```bash
   ngrok http 3000
   ```
3. Update your `.env.local` with the Ngrok forwarding URL:
   ```env
   NEXT_PUBLIC_APP_URL=https://your-ngrok-url.app
   ```

### 4. Triggering the Workflow

1. Navigate to `/admin` in your browser.
2. Click **Trigger Worker**.
3. The frontend will send a request to GitHub to start the Action.
4. Once the Action finishes scraping, it will POST the data back to `/api/webhooks/worker-results`.
5. The frontend will synthesize the article using Gemini and save it to Appwrite.

---

> [!NOTE]  
> The Gemini API call currently uses `gemini-3.1-flash-lite` and respects a 15 RPM rate limit by implementing an artificial delay between cluster syntheses.
