import { DiscoveryEngine } from '../src/lib/scraper/DiscoveryEngine';
import { ExtractionEngine } from '../src/lib/scraper/ExtractionEngine';
import { getPublisher } from '../src/lib/scraper/publishers';
import { BrowserService } from '../src/lib/scraper/BrowserService';

async function runTest() {
    const bbc = getPublisher('bbc');
    if (!bbc) {
        console.error("Could not find BBC publisher config.");
        return;
    }

    const discovery = new DiscoveryEngine();
    const urls = await discovery.discoverArticles(bbc);
    
    if (urls.length === 0) {
        console.error("No URLs discovered for BBC.");
        await BrowserService.getInstance().close();
        return;
    }

    const targetUrl = urls[0];
    console.log(`\nWill extract content from: ${targetUrl}`);

    const extractor = new ExtractionEngine();
    const article = await extractor.extractContent(targetUrl, bbc);

    if (article) {
        console.log('\n--- EXTRACTION SUCCESS ---');
        console.log(`Title: ${article.title}`);
        console.log(`Timestamp: ${article.timestamp}`);
        console.log(`Image: ${article.imageUrl}`);
        console.log(`Content Preview (${article.content.length} chars):`);
        console.log(article.content.substring(0, 300) + '...\n');
    } else {
        console.error("\n--- EXTRACTION FAILED ---");
    }

    await BrowserService.getInstance().close();
}

runTest();
