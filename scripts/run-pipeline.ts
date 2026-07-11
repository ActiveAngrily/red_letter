import { DiscoveryEngine } from '../src/lib/scraper/DiscoveryEngine';
import { ExtractionEngine, ExtractedArticle } from '../src/lib/scraper/ExtractionEngine';
import { publishers } from '../src/lib/scraper/publishers';
import { BrowserService } from '../src/lib/scraper/BrowserService';
import * as fs from 'fs';

async function runPipeline() {
    console.log('Starting Red Letter Autonomous Pipeline (Phase 2: Scraping)...');
    
    const discoveryEngine = new DiscoveryEngine();
    const extractionEngine = new ExtractionEngine();
    const allExtractedArticles: ExtractedArticle[] = [];

    // SET THIS TO TRUE FOR A QUICK TEST RUN
    const IS_TEST_RUN = false;
    const MAX_ARTICLES_PER_PUBLISHER = IS_TEST_RUN ? 3 : 75;

    try {
        // Phase 2: Scraping
        for (const publisher of publishers) {
            console.log(`\n--- Processing Publisher: ${publisher.name} ---`);
            
            // Phase 2: Scraping - Discovery
            console.log('[Phase 2: Discovery Engine Running]');
            const discoveredUrls = await discoveryEngine.discoverArticles(publisher);
            
            // Limit URLs for testing or standard cap
            const targetUrls = discoveredUrls.slice(0, MAX_ARTICLES_PER_PUBLISHER);
            console.log(`[${publisher.name}] Selected ${targetUrls.length} URLs for extraction.`);

            // Phase 2: Scraping - Extraction
            console.log('[Phase 2: Extraction Engine Running]');
            for (let i = 0; i < targetUrls.length; i++) {
                const url = targetUrls[i];
                console.log(`[${publisher.name}] (${i+1}/${targetUrls.length}) Extracting: ${url}`);
                const article = await extractionEngine.extractContent(url, publisher);
                
                if (article) {
                    allExtractedArticles.push(article);
                    console.log(` -> Success! Content length: ${article.content.length}`);
                } else {
                    console.log(` -> Failed to extract sufficient content.`);
                }
            }
        }

        // Staging integration
        console.log(`\n--- Staging Data ---`);
        console.log(`Successfully scraped ${allExtractedArticles.length} total articles.`);
        
        const stagingFile = 'staging_raw_articles.json';
        fs.writeFileSync(stagingFile, JSON.stringify(allExtractedArticles, null, 2));
        console.log(`Wrote raw articles to ${stagingFile}`);
        
        // Phase 3: Clustering Engine Running...
        const { ClusteringEngine } = await import('../src/lib/scraper/ClusteringEngine');
        const clusteringEngine = new ClusteringEngine();
        
        // Use the allExtractedArticles we just scraped, or fallback to staging file if we skipped Phase 2
        let articlesToCluster = allExtractedArticles;
        if (articlesToCluster.length === 0 && fs.existsSync(stagingFile)) {
            console.log('No articles extracted this run. Loading from staging_raw_articles.json...');
            articlesToCluster = JSON.parse(fs.readFileSync(stagingFile, 'utf-8'));
        }

        const verifiedClusters = await clusteringEngine.clusterArticles(articlesToCluster);
        
        const clusterFile = 'staging_clusters.json';
        fs.writeFileSync(clusterFile, JSON.stringify(verifiedClusters, null, 2));
        console.log(`Wrote verified clusters to ${clusterFile}`);
        
        // Phase 4: Generation
        console.log('\n[Phase 4] Writer & Editor Agents Running...');
        const { SynthesisEngine } = await import('../src/lib/scraper/SynthesisEngine');
        const synthesisEngine = new SynthesisEngine();
        const { createAdminClient } = await import('../src/lib/server/appwrite');
        const { ID } = await import('node-appwrite');
        
        const adminClient = await createAdminClient();
        const dbId = process.env.NEXT_PUBLIC_APPWRITE_DATABASE_ID!;
        const articlesCollectionId = process.env.NEXT_PUBLIC_APPWRITE_ARTICLES_COLLECTION_ID!;

        let synthesizedCount = 0;
        let requestCount = 0;
        const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));
        
        for (const cluster of verifiedClusters) {
            if (synthesizedCount >= 50) {
                console.log('Reached 50 synthesized articles limit.');
                break;
            }
            
            let retries = 0;
            const MAX_RETRIES = 3;
            let success = false;
            
            while (!success && retries < MAX_RETRIES) {
                try {
                    // Pace requests to respect API rate limits (15 RPM for free tier)
                    if (requestCount > 0 && requestCount % 14 === 0) {
                        console.log(`[Synthesis] Reached 14 requests. Waiting 60 seconds for API rate limit replenishment...`);
                        await sleep(60000);
                    }
                    requestCount++;
                    
                    const article = await synthesisEngine.synthesize(cluster);
                    if (article) {
                        console.log(`[Synthesis] Saving "${article.title}" to Appwrite...`);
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
                        synthesizedCount++;
                        console.log(` -> Successfully saved article to database (${synthesizedCount}/50).`);
                        success = true;
                    } else {
                        // Empty article, break retry loop
                        break;
                    }
                } catch (err: any) {
                    console.error(`[Synthesis] Failed to synthesize or save cluster (Attempt ${retries + 1}):`, err?.message || err);
                    if (err?.message?.includes('429') || (err && err.status === 429)) {
                        console.log(`[Synthesis] Rate limit hit. Sleeping for 30 seconds...`);
                        await sleep(30000);
                        retries++;
                    } else {
                        // Not a rate limit error, break out
                        break;
                    }
                }
            }
        }
        
        console.log(`\nPipeline Completed Successfully! Synthesized and published ${synthesizedCount} articles.`);

    } catch (error) {
        console.error('Pipeline Failed:', error);
    } finally {
        await BrowserService.getInstance().close();
    }
}

runPipeline();
