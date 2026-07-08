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
    const IS_TEST_RUN = true;
    const MAX_ARTICLES_PER_PUBLISHER = IS_TEST_RUN ? 3 : 50;

    try {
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
        
        // Phase 3: Clustering (Stub)
        console.log('\n[Phase 3] Clustering Engine (Pending Implementation)...');
        
        // Phase 4: Generation (Stub)
        console.log('\n[Phase 4] Writer & Editor Agents (Pending Implementation)...');
        
        console.log('\nPipeline Completed Successfully!');

    } catch (error) {
        console.error('Pipeline Failed:', error);
    } finally {
        await BrowserService.getInstance().close();
    }
}

runPipeline();
