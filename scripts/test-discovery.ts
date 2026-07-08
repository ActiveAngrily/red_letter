import { DiscoveryEngine } from '../src/lib/scraper/DiscoveryEngine';
import { getPublisher } from '../src/lib/scraper/publishers';
import { BrowserService } from '../src/lib/scraper/BrowserService';

async function runTest() {
    const engine = new DiscoveryEngine();
    
    const bbc = getPublisher('bbc');
    if (bbc) {
        const urls = await engine.discoverArticles(bbc);
        console.log(`\nDiscovered ${urls.length} URLs for BBC. First 5:`);
        console.log(urls.slice(0, 5));
    } else {
        console.error("Could not find BBC publisher config.");
    }

    // Close the browser when done
    await BrowserService.getInstance().close();
}

runTest();
