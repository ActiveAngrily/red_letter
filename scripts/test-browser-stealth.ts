import { BrowserService } from '../src/lib/scraper/BrowserService';

async function testStealth() {
    console.log('Testing Browser Stealth...');
    const browserService = BrowserService.getInstance();
    
    try {
        await browserService.initialize();
        const page = await browserService.newPage();
        
        console.log('Navigating to bot detection test page...');
        // bot.sannysoft.com is a standard bot evasion test page
        await page.goto('https://bot.sannysoft.com', { waitUntil: 'networkidle' });
        
        // Take a screenshot to verify visual status
        await page.screenshot({ path: 'stealth-test.png', fullPage: true });
        console.log('Saved screenshot to stealth-test.png');
        
        // Extract basic data to verify DOM interaction
        const webdriverStatus = await page.$eval('td#webdriver-result', (el: Element) => el.textContent);
        console.log(`Webdriver detected: ${webdriverStatus}`);
        
    } catch (e) {
        console.error('Test failed:', e);
    } finally {
        await browserService.close();
    }
}

testStealth();
