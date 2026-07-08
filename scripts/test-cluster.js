import { GoogleGenerativeAI } from "@google/generative-ai";
import Parser from "rss-parser";
import { Client, Databases, Query } from "node-appwrite";
import dotenv from "dotenv";
dotenv.config({ path: ".env.local" });

const parser = new Parser();
const genAI = new GoogleGenerativeAI(process.env.GEMINI_API_KEY || "");
const model = genAI.getGenerativeModel({ model: "gemini-2.5-flash" });

const client = new Client()
    .setEndpoint(process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT)
    .setProject(process.env.NEXT_PUBLIC_APPWRITE_PROJECT)
    .setKey(process.env.APPWRITE_API_KEY);
const databases = new Databases(client);

const CLUSTER_PROMPT = `
You are the Chief Editor of a global news aggregation platform.
I will provide you with a list of headlines from various news publishers.
Your job is to read all the headlines and group the ones that are covering the EXACT same specific news event into a single 'Story Bucket'.
Ignore trivial or highly localized news. Focus on the major events.

Output your response STRICTLY as a JSON array of objects. Do not use markdown blocks. Each object should represent a Story Bucket and follow this schema:
[
  {
    "topic": "A short 3-4 word name for the event (e.g. 'French Election Results')",
    "urls": ["url1", "url2", "url3"] // The links to the headlines covering this event
  }
]
Only group headlines that are truly about the same specific event. A bucket must contain at least 2 URLs (do not create buckets for single articles). Limit to the top 5 most important story buckets globally.
`;

async function run() {
    try {
        console.log("Fetching sources...");
        const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID;
        const sourcesCollectionId = process.env.NEXT_PUBLIC_APPWRITE_SOURCES_COLLECTION_ID;

        const sourcesRes = await databases.listDocuments(dbId, sourcesCollectionId, [
            Query.equal("isActive", true),
            Query.limit(100)
        ]);
        console.log(`Found ${sourcesRes.documents.length} active sources.`);

        let allHeadlines = [];

        await Promise.all(
            sourcesRes.documents.map(async (source) => {
                try {
                    console.log(`Parsing feed: ${source.name}`);
                    const feed = await parser.parseURL(source.rssFeedUrl);
                    const topItems = feed.items.slice(0, 10);
                    topItems.forEach(item => {
                        if (item.title && item.link) {
                            allHeadlines.push({
                                title: item.title,
                                url: item.link,
                                sourceName: source.name
                            });
                        }
                    });
                } catch (e) {
                    console.error(`Error parsing feed for ${source.name} (${source.rssFeedUrl}):`, e.message);
                }
            })
        );

        console.log(`Gathered ${allHeadlines.length} headlines in total.`);

        if (allHeadlines.length === 0) return;

        const headlineListText = allHeadlines
            .map((h, i) => `[ID: ${i}] Source: ${h.sourceName} | Headline: "${h.title}" | URL: ${h.url}`)
            .join("\n");

        console.log("Sending to Gemini for clustering...");
        const result = await model.generateContent([
            { text: CLUSTER_PROMPT },
            { text: "HEADLINES:\n" + headlineListText }
        ]);

        const textResponse = result.response.text();
        console.log("Gemini Response:", textResponse);

        let storyBuckets = [];
        try {
            const cleanJson = textResponse.replace(/```json/g, "").replace(/```/g, "").trim();
            storyBuckets = JSON.parse(cleanJson);
        } catch (e) {
            console.error("Failed to parse Chief Editor output");
            return;
        }

        console.log("Parsed Buckets:", JSON.stringify(storyBuckets, null, 2));

    } catch (e) {
        console.error("Error:", e);
    }
}

run();
