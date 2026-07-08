import { Client, Databases } from "node-appwrite";
import { config } from "dotenv";

config({ path: ".env.local" });

const client = new Client()
    .setEndpoint(process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT)
    .setProject(process.env.NEXT_PUBLIC_APPWRITE_PROJECT)
    .setKey(process.env.APPWRITE_API_KEY);

const databases = new Databases(client);

async function inspect() {
    try {
        const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID;
        const articlesColId = process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID;
        const settingsColId = process.env.NEXT_PUBLIC_APPWRITE_SETTINGS_COLLECTION_ID;

        console.log("DB ID:", dbId);
        console.log("Articles Collection ID:", articlesColId);
        console.log("Settings Collection ID:", settingsColId);

        console.log("\n--- Getting Settings Document ---");
        try {
            const settings = await databases.getDocument(dbId, settingsColId, "global_settings");
            console.log(JSON.stringify(settings, null, 2));
        } catch (e) {
            console.error("Error getting settings:", e.message);
        }

        console.log("\n--- Getting Sample Articles ---");
        try {
            const articles = await databases.listDocuments(dbId, articlesColId, []);
            console.log(`Found ${articles.total} articles.`);
            if (articles.documents.length > 0) {
                console.log("Sample Article Attributes:");
                console.log(Object.keys(articles.documents[0]));
                console.log("\nSample Article imageUrl & sourceUrls:");
                console.log("imageUrl:", articles.documents[0].imageUrl);
                console.log("sources:", articles.documents[0].sources);
            }
        } catch (e) {
            console.error("Error listing articles:", e.message);
        }

        console.log("\n--- Checking Article Collection Attributes ---");
        try {
            const col = await databases.getCollection(dbId, articlesColId);
            console.log("Attributes list:");
            col.attributes.forEach(attr => {
                console.log(`- ${attr.key} (${attr.type}, required: ${attr.required}, array: ${attr.array})`);
            });
        } catch (e) {
            console.error("Error getting collection info:", e.message);
        }

    } catch (error) {
        console.error("Inspect error:", error);
    }
}

inspect();
