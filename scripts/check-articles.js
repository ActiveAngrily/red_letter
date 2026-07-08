import { Client, Databases } from 'node-appwrite';
import dotenv from 'dotenv';
dotenv.config({ path: '.env.local' });

const client = new Client()
    .setEndpoint(process.env.NEXT_PUBLIC_APPWRITE_ENDPOINT)
    .setProject(process.env.NEXT_PUBLIC_APPWRITE_PROJECT)
    .setKey(process.env.APPWRITE_API_KEY);

const databases = new Databases(client);

async function checkArticles() {
    const res = await databases.listDocuments(
        process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID,
        process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID
    );
    console.log(`Found ${res.total} articles in the database.`);
    res.documents.forEach(doc => {
        console.log(`- ${doc.title}`);
        console.log(`  Sources:`, doc.sourceUrls);
    });
}

checkArticles();
