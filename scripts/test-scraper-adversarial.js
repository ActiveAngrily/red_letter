import { fetchArticleContent } from "../src/lib/scraper.ts";

// Set up mock HTML scenarios
const MOCK_SCENARIOS = {
    relativeUrls: {
        html: `
        <!DOCTYPE html>
        <html>
        <body>
            <article>
                <img src="/img-root.jpg" alt="Root relative">
                <img src="./img-dot.jpg" alt="Dot relative">
                <img src="../img-parent.jpg" alt="Dot dot relative">
                <img src="//example.com/img-proto.jpg" alt="Protocol relative">
                <img src="img-path.jpg" alt="Path relative">
            </article>
        </body>
        </html>
        `,
        baseUrl: "https://example.com/section/page.html",
        expected: [
            "https://example.com/img-root.jpg",
            "https://example.com/section/img-dot.jpg",
            "https://example.com/img-parent.jpg",
            "https://example.com/img-proto.jpg",
            "https://example.com/section/img-path.jpg"
        ]
    },
    missingFields: {
        html: `
        <!DOCTYPE html>
        <html>
        <body>
            <article>
                <!-- Missing alt and title completely -->
                <img src="/no-alt-no-title.jpg">
                <!-- Empty alt but has title -->
                <img src="/empty-alt-has-title.jpg" alt="" title="Image Title">
                <!-- Spaces alt -->
                <img src="/spaces-alt.jpg" alt="   ">
            </article>
        </body>
        </html>
        `,
        baseUrl: "https://example.com/page.html",
        expected: [
            { url: "https://example.com/no-alt-no-title.jpg", alt: "" },
            { url: "https://example.com/empty-alt-has-title.jpg", alt: "Image Title" },
            { url: "https://example.com/spaces-alt.jpg", alt: "" }
        ]
    },
    nestedStructures: {
        html: `
        <!DOCTYPE html>
        <html>
        <body>
            <article>
                <!-- Figure with img and figcaption -->
                <figure>
                    <img src="/fig1.jpg" alt="Fig 1">
                    <figcaption>Caption for Fig 1</figcaption>
                </figure>
                
                <!-- Deeply nested image in figure -->
                <figure>
                    <div class="wrapper-1">
                        <div class="wrapper-2">
                            <img src="/fig2.jpg" alt="Fig 2">
                        </div>
                    </div>
                    <figcaption>Caption for Fig 2</figcaption>
                </figure>
                
                <!-- Nested figures case -->
                <figure class="parent">
                    <figure class="child">
                        <img src="/nested-fig.jpg" alt="Nested Fig">
                        <figcaption>Child Caption</figcaption>
                    </figure>
                    <figcaption>Parent Caption</figcaption>
                </figure>
            </article>
        </body>
        </html>
        `,
        baseUrl: "https://example.com/page.html",
        expected: [
            { url: "https://example.com/fig1.jpg", alt: "Fig 1", caption: "Caption for Fig 1" },
            { url: "https://example.com/fig2.jpg", alt: "Fig 2", caption: "Caption for Fig 2" },
            // For nested figures, we expect to see how figcaptions are concatenated or resolved
            { url: "https://example.com/nested-fig.jpg", alt: "Nested Fig" } // caption to be checked dynamically
        ]
    },
    adFilters: {
        html: `
        <!DOCTYPE html>
        <html>
        <body>
            <header>
                <img src="/header-img.jpg" alt="Header Image">
            </header>
            <nav>
                <img src="/nav-img.jpg" alt="Nav Image">
            </nav>
            <article>
                <!-- Valid content image -->
                <img src="/content-img.jpg" alt="Valid Content Image">
                
                <!-- Image inside ad containers by class/id -->
                <div class="sidebar-ad-container">
                    <img src="/ad-sidebar.jpg" alt="Sidebar Ad">
                </div>
                <div id="banner-ads-top">
                    <img src="/ad-banner.jpg" alt="Banner Ad">
                </div>
                <aside>
                    <img src="/aside-img.jpg" alt="Aside Image">
                </aside>
                
                <!-- Images filtered by URL pattern -->
                <img src="/pixel.gif" alt="Pixel URL">
                <img src="/analytics/beacon.jpg" alt="Beacon URL">
                <img src="/adserver/ad.jpg" alt="Ad URL">
                
                <!-- Images filtered by Alt text patterns -->
                <img src="/image-1.jpg" alt="spacer">
                <img src="/image-2.jpg" alt="advertisement">
                <img src="/image-3.jpg" alt="Company Logo">
            </article>
            <footer>
                <img src="/footer-img.jpg" alt="Footer Image">
            </footer>
        </body>
        </html>
        `,
        baseUrl: "https://example.com/page.html",
        expected: [
            "https://example.com/content-img.jpg"
        ]
    },
    regexFalsePositives: {
        html: `
        <!DOCTYPE html>
        <html>
        <body>
            <article>
                <!-- Valid content images with alt texts that might trigger ad boundary filter (/ad\\b/i) -->
                <img src="/sad.jpg" alt="A sad face">
                <img src="/bad.jpg" alt="A bad apple">
                <img src="/glad.jpg" alt="A glad person">
                <img src="/mad.jpg" alt="A mad scientist">
                <img src="/road.jpg" alt="A road trip">
                <img src="/head.jpg" alt="Close-up head shot">
                <img src="/upload.jpg" alt="Upload button image">
                <img src="/normal-ad.jpg" alt="Advertisement image"> <!-- This is a real ad, should be filtered -->
                <img src="/normal.jpg" alt="Normal alt text">
            </article>
        </body>
        </html>
        `,
        baseUrl: "https://example.com/page.html",
        expected: [
            "https://example.com/sad.jpg",
            "https://example.com/bad.jpg",
            "https://example.com/glad.jpg",
            "https://example.com/mad.jpg",
            "https://example.com/road.jpg",
            "https://example.com/head.jpg",
            "https://example.com/upload.jpg",
            "https://example.com/normal.jpg"
        ]
    }
};

let currentHtml = "";

// Mock global fetch to return the html dynamically
globalThis.fetch = async (url) => {
    return {
        ok: true,
        status: 200,
        statusText: "OK",
        text: async () => currentHtml,
    };
};

async function runTests() {
    console.log("=== RUNNING ADVERSARIAL SCRAPER TESTS ===\n");
    let hasFailure = false;

    // Test Case 1: Relative URLs
    {
        console.log("--- Test Case 1: Relative URLs ---");
        const scenario = MOCK_SCENARIOS.relativeUrls;
        currentHtml = scenario.html;
        const article = await fetchArticleContent(scenario.baseUrl);
        if (!article) {
            console.error("FAIL: Scraper returned null for relativeUrls scenario");
            hasFailure = true;
        } else {
            const urls = article.images.map(img => img.url);
            console.log("Scraped URLs:", urls);
            let matches = true;
            if (urls.length !== scenario.expected.length) {
                console.error(`FAIL: Expected ${scenario.expected.length} images, got ${urls.length}`);
                matches = false;
            } else {
                for (let i = 0; i < urls.length; i++) {
                    if (urls[i] !== scenario.expected[i]) {
                        console.error(`FAIL: Expected URL ${scenario.expected[i]}, got ${urls[i]}`);
                        matches = false;
                    }
                }
            }
            if (matches) console.log("PASS: Relative URLs resolved correctly.");
            else hasFailure = true;
        }
        console.log();
    }

    // Test Case 2: Missing Alt or Caption Fields
    {
        console.log("--- Test Case 2: Missing Alt or Caption Fields ---");
        const scenario = MOCK_SCENARIOS.missingFields;
        currentHtml = scenario.html;
        const article = await fetchArticleContent(scenario.baseUrl);
        if (!article) {
            console.error("FAIL: Scraper returned null for missingFields scenario");
            hasFailure = true;
        } else {
            console.log("Scraped images:", JSON.stringify(article.images, null, 2));
            let matches = true;
            
            // Format check: url must be string, alt must be string, caption must be string or undefined (no caption property when undefined)
            article.images.forEach((img, idx) => {
                if (typeof img.url !== "string") {
                    console.error(`FAIL at index ${idx}: URL is not a string`);
                    matches = false;
                }
                if (typeof img.alt !== "string") {
                    console.error(`FAIL at index ${idx}: Alt is not a string`);
                    matches = false;
                }
                if (img.hasOwnProperty("caption") && typeof img.caption !== "string") {
                    console.error(`FAIL at index ${idx}: Caption exists but is not a string`);
                    matches = false;
                }
            });

            if (article.images.length !== scenario.expected.length) {
                console.error(`FAIL: Expected ${scenario.expected.length} images, got ${article.images.length}`);
                matches = false;
            } else {
                for (let i = 0; i < article.images.length; i++) {
                    const expected = scenario.expected[i];
                    const actual = article.images[i];
                    if (actual.url !== expected.url) {
                        console.error(`FAIL at index ${i}: Expected URL ${expected.url}, got ${actual.url}`);
                        matches = false;
                    }
                    if (actual.alt !== expected.alt) {
                        console.error(`FAIL at index ${i}: Expected Alt "${expected.alt}", got "${actual.alt}"`);
                        matches = false;
                    }
                    if (actual.hasOwnProperty("caption")) {
                        console.error(`FAIL at index ${i}: Expected caption to be absent, but it was "${actual.caption}"`);
                        matches = false;
                    }
                }
            }
            if (matches) console.log("PASS: Missing alt/caption fields handled correctly according to schema.");
            else hasFailure = true;
        }
        console.log();
    }

    // Test Case 3: Nested Structures
    {
        console.log("--- Test Case 3: Nested Structures ---");
        const scenario = MOCK_SCENARIOS.nestedStructures;
        currentHtml = scenario.html;
        const article = await fetchArticleContent(scenario.baseUrl);
        if (!article) {
            console.error("FAIL: Scraper returned null for nestedStructures scenario");
            hasFailure = true;
        } else {
            console.log("Scraped images:", JSON.stringify(article.images, null, 2));
            let matches = true;
            
            // Check fig1
            const img1 = article.images.find(img => img.url.includes("fig1.jpg"));
            if (!img1 || img1.caption !== "Caption for Fig 1") {
                console.error("FAIL: Figure 1 image or caption not found correctly");
                matches = false;
            }

            // Check fig2 (nested divs inside figure)
            const img2 = article.images.find(img => img.url.includes("fig2.jpg"));
            if (!img2 || img2.caption !== "Caption for Fig 2") {
                console.error("FAIL: Figure 2 nested image or caption not found correctly");
                matches = false;
            }

            // Check nested figure
            const imgNested = article.images.find(img => img.url.includes("nested-fig.jpg"));
            if (!imgNested) {
                console.error("FAIL: Nested figure image not found");
                matches = false;
            } else {
                console.log(`Nested figure resolved caption: "${imgNested.caption}"`);
            }

            if (matches) console.log("PASS: Nested structures parsed correctly.");
            else hasFailure = true;
        }
        console.log();
    }

    // Test Case 4: Ad and Tracker Exclusions
    {
        console.log("--- Test Case 4: Ad and Tracker Exclusions ---");
        const scenario = MOCK_SCENARIOS.adFilters;
        currentHtml = scenario.html;
        const article = await fetchArticleContent(scenario.baseUrl);
        if (!article) {
            console.error("FAIL: Scraper returned null for adFilters scenario");
            hasFailure = true;
        } else {
            const urls = article.images.map(img => img.url);
            console.log("Scraped URLs:", urls);
            let matches = true;
            if (urls.length !== scenario.expected.length) {
                console.error(`FAIL: Expected ${scenario.expected.length} images, got ${urls.length}`);
                matches = false;
            } else {
                if (urls[0] !== scenario.expected[0]) {
                    console.error(`FAIL: Expected ${scenario.expected[0]}, got ${urls[0]}`);
                    matches = false;
                }
            }
            if (matches) console.log("PASS: Ad and tracker structures excluded correctly.");
            else hasFailure = true;
        }
        console.log();
    }

    // Test Case 5: Regex False Positives (Adversarial stress-test)
    {
        console.log("--- Test Case 5: Regex False Positives (Adversarial) ---");
        const scenario = MOCK_SCENARIOS.regexFalsePositives;
        currentHtml = scenario.html;
        const article = await fetchArticleContent(scenario.baseUrl);
        if (!article) {
            console.error("FAIL: Scraper returned null for regexFalsePositives scenario");
            hasFailure = true;
        } else {
            const urls = article.images.map(img => img.url);
            console.log("Scraped URLs:", urls);
            console.log("Images that were EXCLUDED:");
            const allUrls = [
                "https://example.com/sad.jpg",
                "https://example.com/bad.jpg",
                "https://example.com/glad.jpg",
                "https://example.com/mad.jpg",
                "https://example.com/road.jpg",
                "https://example.com/head.jpg",
                "https://example.com/upload.jpg",
                "https://example.com/normal-ad.jpg",
                "https://example.com/normal.jpg"
            ];
            const excluded = allUrls.filter(u => !urls.includes(u));
            console.log(excluded);

            let matches = true;
            scenario.expected.forEach(expectedUrl => {
                if (!urls.includes(expectedUrl)) {
                    console.error(`FAIL: Valid image with URL "${expectedUrl}" was incorrectly filtered out!`);
                    matches = false;
                }
            });

            if (matches) {
                console.log("PASS: No false positives in regex alt-text filtering.");
            } else {
                console.error("FAIL: False positives detected in regex alt-text filtering.");
                hasFailure = true;
            }
        }
        console.log();
    }

    if (hasFailure) {
        console.error("=== SOME TESTS FAILED! ===");
        process.exit(1);
    } else {
        console.log("=== ALL ADVERSARIAL TESTS PASSED successfully! ===");
    }
}

runTests().catch(err => {
    console.error("Unhandled error:", err);
    process.exit(1);
});
