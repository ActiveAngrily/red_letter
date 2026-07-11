import { ClusteringEngine } from '../src/lib/scraper/ClusteringEngine';
import { SynthesisEngine } from '../src/lib/scraper/SynthesisEngine';
import { createAdminClient } from '../src/lib/server/appwrite';
import { ID } from 'node-appwrite';
import * as fs from 'fs';

async function testPhase3And4() {
    console.log('--- Testing Phase 3 and 4 ---');
    
    if (!fs.existsSync('staging_raw_articles.json')) {
        console.error('staging_raw_articles.json not found!');
        return;
    }

    const rawArticles = JSON.parse(fs.readFileSync('staging_raw_articles.json', 'utf-8'));
    console.log(`Loaded ${rawArticles.length} raw articles from staging.`);

    if (rawArticles.length > 0) {
        const dummy = { ...rawArticles[0] };
        dummy.publisherId = 'ap';
        dummy.title = dummy.title + " (AP version)";
        dummy.url = 'https://apnews.com/fake-duplicate';
        rawArticles.push(dummy);
        console.log(`Injected a fake AP duplicate of BBC article [0] to force a cluster.`);
    }

    const clusteringEngine = new ClusteringEngine();
    const verifiedClusters = await clusteringEngine.clusterArticles(rawArticles);

    console.log(`Generated ${verifiedClusters.length} verified clusters.`);
    
    if (verifiedClusters.length === 0) return;

    const synthesisEngine = new SynthesisEngine();
    const adminClient = await createAdminClient();
    const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID!;
    const articlesCollectionId = process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID!;

    const testCluster = verifiedClusters[0];
    const article = await synthesisEngine.synthesize(testCluster);

    if (article) {
        console.log('\n--- SYNTHESIZED ARTICLE ---');
        console.log('Title:', article.title);
        console.log('Sources:', article.sources);
        console.log('Content preview:', article.content.substring(0, 300) + '...');

        try {
            await adminClient.databases.createDocument(
                dbId,
                articlesCollectionId,
                ID.unique(),
                {
                    title: article.title,
                    summary: article.summary,
                    markdownContent: article.content,
                    imageUrl: article.imageUrl || null,
                    category: 'News',
                    author: "Red Letter AI",
                    sources: article.sources
                }
            );
            console.log('\n-> SUCCESSFULLY saved to Appwrite Database!');
        } catch (e) {
            console.error('Failed to save to Appwrite:', e);
        }
    }
}

testPhase3And4();
