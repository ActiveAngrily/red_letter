import { fetchArticleContent } from "../src/lib/scraper.ts";

// Helper to run the scraper on a specific HTML payload and URL
async function testScrape(url, html) {
    // Mock the global fetch for this specific call
    const originalFetch = globalThis.fetch;
    globalThis.fetch = async (fetchUrl) => {
        if (fetchUrl === url) {
            return {
                ok: true,
                status: 200,
                statusText: "OK",
                text: async () => html,
            };
        }
        return {
            ok: false,
            status: 404,
            statusText: "Not Found",
            text: async () => "",
        };
    };

    try {
        const result = await fetchArticleContent(url);
        return result;
    } finally {
        // Restore original fetch
        globalThis.fetch = originalFetch;
    }
}

// Keep track of all test results
const results = {
    passed: 0,
    failed: 0,
    failures: []
};

function assert(condition, message, context = "") {
    if (condition) {
        results.passed++;
    } else {
        results.failed++;
        results.failures.push(`${message} ${context ? `(${context})` : ""}`);
        console.error(`❌ FAIL: ${message}`, context);
    }
}

async function runTests() {
    console.log("=== Running Extended Scraper Boundary Condition Tests ===\n");

    // ==========================================
    // Category 1: Relative Image URLs
    // ==========================================
    console.log("Testing Category 1: Relative Image URLs...");
    
    const baseUrls = [
        "https://example.com/article",
        "https://example.com/dir/subdir/article",
        "https://example.com/dir/subdir/article/",
        "http://example.com/article?query=123"
    ];

    const htmlRelative = `
        <article>
            <img src="/img-root.jpg" alt="Root relative">
            <img src="./img-cur.jpg" alt="Current relative">
            <img src="../img-parent.jpg" alt="Parent relative">
            <img src="img-bare.jpg" alt="Bare relative">
            <img src="//example.org/img-proto.jpg" alt="Protocol relative">
            <img src="https://example.net/img-abs.jpg" alt="Absolute url">
        </article>
    `;

    // Test resolution for each base URL
    for (const baseUrl of baseUrls) {
        const res = await testScrape(baseUrl, htmlRelative);
        assert(res !== null, "Result should not be null", `Base: ${baseUrl}`);
        if (!res) continue;

        const imgs = res.images;
        assert(imgs.length === 6, `Expected 6 images, got ${imgs.length}`, `Base: ${baseUrl}`);

        // Define expected URLs based on base URL
        let expected = [];
        if (baseUrl === "https://example.com/article") {
            expected = [
                "https://example.com/img-root.jpg",
                "https://example.com/img-cur.jpg",
                "https://example.com/img-parent.jpg",
                "https://example.com/img-bare.jpg",
                "https://example.org/img-proto.jpg",
                "https://example.net/img-abs.jpg"
            ];
        } else if (baseUrl === "https://example.com/dir/subdir/article") {
            expected = [
                "https://example.com/img-root.jpg",
                "https://example.com/dir/subdir/img-cur.jpg",
                "https://example.com/dir/img-parent.jpg",
                "https://example.com/dir/subdir/img-bare.jpg",
                "https://example.org/img-proto.jpg",
                "https://example.net/img-abs.jpg"
            ];
        } else if (baseUrl === "https://example.com/dir/subdir/article/") {
            expected = [
                "https://example.com/img-root.jpg",
                "https://example.com/dir/subdir/article/img-cur.jpg",
                "https://example.com/dir/subdir/img-parent.jpg",
                "https://example.com/dir/subdir/article/img-bare.jpg",
                "https://example.org/img-proto.jpg",
                "https://example.net/img-abs.jpg"
            ];
        } else if (baseUrl === "http://example.com/article?query=123") {
            expected = [
                "http://example.com/img-root.jpg",
                "http://example.com/img-cur.jpg",
                "http://example.com/img-parent.jpg",
                "http://example.com/img-bare.jpg",
                "http://example.org/img-proto.jpg",
                "https://example.net/img-abs.jpg"
            ];
        }

        for (let i = 0; i < expected.length; i++) {
            const actualUrl = imgs[i] ? imgs[i].url : undefined;
            assert(actualUrl === expected[i], `Expected resolved URL at index ${i} to be "${expected[i]}", got "${actualUrl}"`, `Base: ${baseUrl}`);
        }
    }

    // ==========================================
    // Category 2: Missing Alt Texts and Captions
    // ==========================================
    console.log("\nTesting Category 2: Missing Alt Texts and Captions...");

    const htmlAltCaption = `
        <article>
            <!-- 1. Normal image with alt and figure caption -->
            <figure>
                <img src="/img1.jpg" alt="Alt One">
                <figcaption>Caption One</figcaption>
            </figure>
            <!-- 2. Image with empty alt, but has figure caption -->
            <figure>
                <img src="/img2.jpg" alt="">
                <figcaption>Caption Two</figcaption>
            </figure>
            <!-- 3. Image with no alt attribute, but has figure caption -->
            <figure>
                <img src="/img3.jpg">
                <figcaption>Caption Three</figcaption>
            </figure>
            <!-- 4. Image with whitespace-only alt and no caption -->
            <img src="/img4.jpg" alt="   ">
            <!-- 5. Image with alt but no figure caption -->
            <img src="/img5.jpg" alt="Alt Five">
            <!-- 6. Figure has empty figcaption -->
            <figure>
                <img src="/img6.jpg" alt="Alt Six">
                <figcaption></figcaption>
            </figure>
            <!-- 7. Figure has figcaption with whitespace only -->
            <figure>
                <img src="/img7.jpg" alt="Alt Seven">
                <figcaption>   </figcaption>
            </figure>
        </article>
    `;

    const resAltCaption = await testScrape("https://example.com/article", htmlAltCaption);
    if (resAltCaption) {
        const imgs = resAltCaption.images;
        assert(imgs.length === 7, `Expected 7 images, got ${imgs.length}`);

        // Image 1: Alt One, Caption One
        assert(imgs[0] && imgs[0].alt === "Alt One", "Image 1: should have alt 'Alt One'");
        assert(imgs[0] && imgs[0].caption === "Caption One", "Image 1: should have caption 'Caption One'");

        // Image 2: Empty alt, Caption Two
        assert(imgs[1] && imgs[1].alt === "", "Image 2: should have empty alt ''", `Got: ${imgs[1]?.alt}`);
        assert(imgs[1] && imgs[1].caption === "Caption Two", "Image 2: should have caption 'Caption Two'");

        // Image 3: No alt attribute -> should default to empty string
        assert(imgs[2] && imgs[2].alt === "", "Image 3: should have empty alt", `Got: ${imgs[2]?.alt}`);
        assert(imgs[2] && imgs[2].caption === "Caption Three", "Image 3: should have caption 'Caption Three'");

        // Image 4: Whitespace-only alt -> should be trimmed to empty string
        assert(imgs[3] && imgs[3].alt === "", "Image 4: should trim alt to empty string", `Got: "${imgs[3]?.alt}"`);
        assert(imgs[3] && !('caption' in imgs[3]), "Image 4: should not have caption key");

        // Image 5: Alt Five, no caption
        assert(imgs[4] && imgs[4].alt === "Alt Five", "Image 5: should have alt 'Alt Five'");
        assert(imgs[4] && !('caption' in imgs[4]), "Image 5: should not have caption key");

        // Image 6: Figure with empty figcaption
        assert(imgs[5] && imgs[5].alt === "Alt Six", "Image 6: should have alt 'Alt Six'");
        assert(imgs[5] && !('caption' in imgs[5]), "Image 6: should not have caption key (since it is empty/falsy)");

        // Image 7: Figure with whitespace-only figcaption
        assert(imgs[6] && imgs[6].alt === "Alt Seven", "Image 7: should have alt 'Alt Seven'");
        assert(imgs[6] && !('caption' in imgs[6]), "Image 7: should not have caption key (trimmed to empty/falsy)");
    }

    // ==========================================
    // Category 3: Nested Structures
    // ==========================================
    console.log("\nTesting Category 3: Nested Structures...");

    const htmlNested = `
        <article>
            <!-- A. Complex nesting: paragraph inside article inside figure -->
            <figure class="nested-fig">
                <div>
                    <span>
                        <img src="/nested1.jpg" alt="Nested One">
                    </span>
                </div>
                <figcaption>Nested Caption One</figcaption>
            </figure>

            <!-- B. Deep nesting of figure inside figure (unusual but possible) -->
            <figure class="outer-fig">
                <figcaption>Outer Caption</figcaption>
                <figure class="inner-fig">
                    <img src="/nested2.jpg" alt="Inner Image">
                    <figcaption>Inner Caption</figcaption>
                </figure>
            </figure>

            <!-- C. Outer image, inner figure -->
            <figure class="outer-fig-2">
                <img src="/nested3.jpg" alt="Outer Image 2">
                <figure class="inner-fig-2">
                    <figcaption>Inner Caption 2</figcaption>
                </figure>
            </figure>

            <!-- D. Multiple images inside single figure -->
            <figure class="multi-fig">
                <img src="/nested4.jpg" alt="Multi One">
                <img src="/nested5.jpg" alt="Multi Two">
                <figcaption>Shared Caption</figcaption>
            </figure>
        </article>
    `;

    const resNested = await testScrape("https://example.com/article", htmlNested);
    if (resNested) {
        const imgs = resNested.images;
        
        // Let's see how many images nested parser finds
        console.log(`Parsed nested images: ${JSON.stringify(imgs, null, 2)}`);

        // Assertions
        assert(imgs.length === 5, `Expected 5 nested images, got ${imgs.length}`);

        // Image A: Should find figcaption even through nested div/span
        assert(imgs[0] && imgs[0].url === "https://example.com/nested1.jpg", "Image A url match");
        assert(imgs[0] && imgs[0].caption === "Nested Caption One", `Image A should have caption 'Nested Caption One', got: "${imgs[0]?.caption}"`);

        // Image B: Inner image should get Inner Caption, NOT Outer Caption
        assert(imgs[1] && imgs[1].url === "https://example.com/nested2.jpg", "Image B url match");
        assert(imgs[1] && imgs[1].caption === "Inner Caption", `Image B should have caption 'Inner Caption', got: "${imgs[1]?.caption}"`);

        // Image C: Outer Image 2 is inside outer-fig-2, which has a sub-figure inner-fig-2 with "Inner Caption 2"
        // Let's observe if the parser incorrectly assigns "Inner Caption 2" to "Outer Image 2"
        assert(imgs[2] && imgs[2].url === "https://example.com/nested3.jpg", "Image C url match");
        assert(imgs[2] && !('caption' in imgs[2]), "Outer image should not inherit inner figure's caption (nested figure caption leak)");
        console.log(`Image C caption found: ${imgs[2]?.caption}`);
        
        // Image D: Multiple images under same figure
        assert(imgs[3] && imgs[3].url === "https://example.com/nested4.jpg", "Image D1 url match");
        assert(imgs[3] && imgs[3].caption === "Shared Caption", "Image D1 should share caption");
        assert(imgs[4] && imgs[4].url === "https://example.com/nested5.jpg", "Image D2 url match");
        assert(imgs[4] && imgs[4].caption === "Shared Caption", "Image D2 should share caption");
    }

    // ==========================================
    // Category 4: Ad/Tracker URL Exclusions (False Positives/Negatives)
    // ==========================================
    console.log("\nTesting Category 4: Ad/Tracker URL Exclusions...");

    const htmlAds = `
        <article>
            <!-- 1. Real image containing 'icon' in the filename (e.g. iconic building) -->
            <img src="/assets/new-iconic-building.jpg" alt="Iconic Building">
            <!-- 2. Real image containing 'logo' in filename (e.g. logo design process) -->
            <img src="/assets/logo-design-process.jpg" alt="Logo Design">
            <!-- 3. Real image containing 'avatar' (e.g. avatar movie review) -->
            <img src="/assets/avatar-movie-review.jpg" alt="Avatar Movie Review">
            <!-- 4. Real image containing 'beacon' (e.g. beacon hill park) -->
            <img src="/assets/beacon-hill-park.jpg" alt="Beacon Hill Park">

            <!-- 5. Ad from an ad subdomain, but not matching keyword in filename -->
            <img src="https://ads.partner-site.com/get-banner.jpg" alt="Promoted Offer">
            <!-- 6. Ad image in a div that doesn't have ad- classes -->
            <div>
                <img src="https://example-tracker.com/track-impression.png" alt="A nice picture">
            </div>

            <!-- 7. Spacer alt keyword check -->
            <img src="/assets/spacer.jpg" alt="spacer image">
            <!-- 8. Real image with alt containing 'ad' as a word boundary check -->
            <img src="/assets/road-trip.jpg" alt="A road trip adventure">
        </article>
    `;

    const resAds = await testScrape("https://example.com/article", htmlAds);
    if (resAds) {
        const imgs = resAds.images;
        console.log(`Parsed Ad/Tracker test images: ${JSON.stringify(imgs, null, 2)}`);

        // Let's see which ones got through.
        // We expect 1, 2, 3, 4, 8 to be included since they are legitimate images.
        // We expect 5, 6, 7 to be excluded.
        // Let's run assertions to see how the scraper handles them.
        
        const urls = imgs.map(i => i.url);

        // Check false positives (legitimate images that were incorrectly excluded)
        assert(urls.includes("https://example.com/assets/new-iconic-building.jpg"), "Legitimate 'iconic' image should be included (False Positive check)");
        assert(urls.includes("https://example.com/assets/logo-design-process.jpg"), "Legitimate 'logo' image should be included (False Positive check)");
        assert(urls.includes("https://example.com/assets/avatar-movie-review.jpg"), "Legitimate 'avatar' image should be included (False Positive check)");
        assert(urls.includes("https://example.com/assets/beacon-hill-park.jpg"), "Legitimate 'beacon' image should be included (False Positive check)");
        assert(urls.includes("https://example.com/assets/road-trip.jpg"), "Legitimate 'road trip' image should be included (Alt 'ad' word boundary check)");

        // Check false negatives (ads/trackers that were incorrectly included)
        assert(!urls.includes("https://ads.partner-site.com/get-banner.jpg"), "Ad subdomain banner should be excluded (False Negative check)");
        assert(!urls.includes("https://example-tracker.com/track-impression.png"), "Tracker png should be excluded (False Negative check)");
        assert(!urls.includes("https://example.com/assets/spacer.jpg"), "Spacer alt should be excluded");
    }

    // ==========================================
    // Category 5: Schema and Output Format
    // ==========================================
    console.log("\nTesting Category 5: Schema and Output Format...");
    
    if (resAltCaption) {
        for (let i = 0; i < resAltCaption.images.length; i++) {
            const img = resAltCaption.images[i];
            
            // Check that all required properties exist and are of correct type
            assert(typeof img.url === "string", `Image ${i}: url should be string`, `Type: ${typeof img.url}`);
            assert(typeof img.alt === "string", `Image ${i}: alt should be string`, `Type: ${typeof img.alt}`);
            
            // Check that optional property is of correct type if it exists
            if ('caption' in img) {
                assert(typeof img.caption === "string", `Image ${i}: caption should be string`, `Type: ${typeof img.caption}`);
            }

            // Verify no extra properties are present
            const allowedKeys = ["url", "alt", "caption"];
            const actualKeys = Object.keys(img);
            const extraKeys = actualKeys.filter(k => !allowedKeys.includes(k));
            assert(extraKeys.length === 0, `Image ${i}: Should not contain extra properties`, `Extra: ${extraKeys.join(", ")}`);
        }
    }

    console.log("\n=== Test Run Completed ===");
    console.log(`Passed: ${results.passed}`);
    console.log(`Failed: ${results.failed}`);
    if (results.failed > 0) {
        console.log("\nFailed Assertions:");
        results.failures.forEach((f, idx) => console.log(`${idx + 1}. ${f}`));
        process.exit(1);
    } else {
        console.log("\nAll extended test assertions passed!");
        process.exit(0);
    }
}

runTests().catch((err) => {
    console.error("Test suite runner crashed:", err);
    process.exit(1);
});
