import { ClusteringEngine } from '../src/lib/scraper/ClusteringEngine';
import * as fs from 'fs';

async function testClustering() {
    console.log('--- Testing Phase 3: Clustering Engine ---');
    
    if (!fs.existsSync('staging_raw_articles.json')) {
        console.error('staging_raw_articles.json not found!');
        return;
    }

    const rawArticles = JSON.parse(fs.readFileSync('staging_raw_articles.json', 'utf-8'));
    console.log(`Loaded ${rawArticles.length} raw articles from staging.`);

    // To test clustering effectively, let's inject a duplicate of a BBC article as an AP article so it clusters.
    // In our live run, the headlines from BBC and AP were completely different topics, so they won't cluster naturally.
    if (rawArticles.length > 0) {
        const dummy = { ...rawArticles[0] };
        dummy.publisherId = 'ap'; // fake an AP publisher
        dummy.title = dummy.title + " (AP version)";
        dummy.url = 'https://apnews.com/fake-duplicate';
        rawArticles.push(dummy);
        console.log(`Injected a fake AP duplicate of BBC article [0] to force a successful cluster.`);
    }

    const clusteringEngine = new ClusteringEngine();
    const verifiedClusters = await clusteringEngine.clusterArticles(rawArticles);

    console.log('\n--- Final Verified Clusters ---');
    console.log(JSON.stringify(verifiedClusters, null, 2));
}

testClustering();
