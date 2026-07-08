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
        const settingsColId = process.env.NEXT_PUBLIC_APPWRITE_SETTINGS_COLLECTION_ID;

        console.log("DB ID:", dbId);
        console.log("Settings Collection ID:", settingsColId);

        console.log("\n--- Checking Settings Collection Attributes ---");
        try {
            const col = await databases.getCollection(dbId, settingsColId);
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
