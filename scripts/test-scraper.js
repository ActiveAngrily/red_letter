import { fetchArticleContent } from "../src/lib/scraper.ts";

const MOCK_HTML = `
<!DOCTYPE html>
<html>
<head>
    <title>Mock News Article</title>
    <meta property="og:title" content="Mock Article Title">
    <meta property="og:description" content="This is a description of the mock article.">
    <meta property="article:published_time" content="2026-07-07T12:00:00Z">
    <meta property="og:image" content="https://example.com/hero.jpg">
</head>
<body>
    <header>
        <img src="/logo.png" alt="Site Logo" width="120" height="40">
        <nav>
            <img src="/nav-icon.svg" alt="Navigation icon">
        </nav>
    </header>
    <article>
        <h1>Mock Article Title</h1>
        <p>This is the first paragraph of our amazing article.</p>
        
        <!-- Image 1: Valid image with caption and alt -->
        <figure>
            <img src="images/valid-image-1.jpg" alt="A beautiful landscape">
            <figcaption>Landscape of the valley in early morning.</figcaption>
        </figure>

        <p>Some more text here.</p>

        <!-- Image 2: Relative URL image (needs resolution) -->
        <img src="/assets/relative-img.png" alt="Relative Image Path">

        <!-- Image 3: SVG (should be filtered out) -->
        <img src="https://example.com/icon.svg" alt="SVG Icon">

        <!-- Image 4: GIF (should be filtered out) -->
        <img src="https://example.com/animation.gif" alt="GIF Anim">

        <!-- Image 5: Ad / Tracking pixel (should be filtered out) -->
        <img src="https://example.com/pixel/adserver?id=123" alt="Tracking Pixel">
        <img src="https://doubleclick.net/ad.jpg" alt="Ad Image">
        <img src="https://example.com/spacer.gif" alt="Spacer">

        <!-- Image 6: Small image (should be filtered out) -->
        <img src="https://example.com/small.jpg" alt="Small Avatar" width="30" height="30">

        <!-- Image 7: Duplicate image (should be filtered out) -->
        <img src="/assets/relative-img.png" alt="Duplicate relative Image Path">

        <!-- Image 8: Valid absolute URL image without caption -->
        <img src="https://example.com/photo.jpg" alt="Valid Absolute Photo">

    </article>
    <footer>
        <img src="/footer-logo.png" alt="Footer Logo">
    </footer>
</body>
</html>
`;

// Mock fetch
globalThis.fetch = async (url) => {
    return {
        ok: true,
        status: 200,
        statusText: "OK",
        text: async () => MOCK_HTML,
    };
};

async function runTest() {
    console.log("Running scraper test...");
    const article = await fetchArticleContent("https://example.com/article-url");

    if (!article) {
        console.error("Test failed: Scraper returned null");
        process.exit(1);
    }

    console.log("Scrape result metadata:");
    console.log(`Title: ${article.title}`);
    console.log(`Description: ${article.description}`);
    console.log(`ImageUrl: ${article.imageUrl}`);
    console.log(`PublishedAt: ${article.publishedAt}`);
    
    console.log("\nExtracted Images:");
    console.log(JSON.stringify(article.images, null, 2));

    // Verification asserts
    const expectedImages = [
        {
            url: "https://example.com/images/valid-image-1.jpg",
            alt: "A beautiful landscape",
            caption: "Landscape of the valley in early morning."
        },
        {
            url: "https://example.com/assets/relative-img.png",
            alt: "Relative Image Path"
        },
        {
            url: "https://example.com/photo.jpg",
            alt: "Valid Absolute Photo"
        }
    ];

    if (article.images.length !== expectedImages.length) {
        console.error(`Assertion failed: Expected ${expectedImages.length} images, got ${article.images.length}`);
        process.exit(1);
    }

    for (let i = 0; i < expectedImages.length; i++) {
        const expected = expectedImages[i];
        const actual = article.images[i];
        if (actual.url !== expected.url) {
            console.error(`Assertion failed at index ${i}: Expected URL ${expected.url}, got ${actual.url}`);
            process.exit(1);
        }
        if (actual.alt !== expected.alt) {
            console.error(`Assertion failed at index ${i}: Expected Alt "${expected.alt}", got "${actual.alt}"`);
            process.exit(1);
        }
        if (actual.caption !== expected.caption) {
            console.error(`Assertion failed at index ${i}: Expected Caption "${expected.caption}", got "${actual.caption}"`);
            process.exit(1);
        }
    }

    console.log("\nAll assertions passed successfully!");
}

runTest().catch((err) => {
    console.error("Unexpected error in test:", err);
    process.exit(1);
});
