import { Client, Databases } from "node-appwrite";
import dotenv from "dotenv";
dotenv.config({ path: ".env.local" });

const client = new Client()
    .setEndpoint(process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT)
    .setProject(process.env.NEXT_PUBLIC_APPWRITE_PROJECT)
    .setKey(process.env.APPWRITE_API_KEY);

const databases = new Databases(client);
const databaseId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID;
const collectionId = process.env.NEXT_PUBLIC_APPWRITE_SETTINGS_COLLECTION_ID;

async function check() {
    const col = await databases.getCollection(databaseId, collectionId);
    const attr = col.attributes.find(a => a.key === 'articlesPerFeed');
    console.log(JSON.stringify(attr, null, 2));
}
check();
