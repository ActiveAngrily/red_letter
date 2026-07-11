import { GoogleGenAI } from '@google/genai';

async function test() {
    const ai = new GoogleGenAI({ apiKey: process.env.GEMINI_API_KEY });
    
    // Test embedding
    const embedRes = await ai.models.embedContent({
        model: 'gemini-embedding-2',
        contents: ['Apple launches new iPhone', 'Google announces new Pixel']
    });
    
    console.log("Response keys:", Object.keys(embedRes));
    console.log("Embeddings:", JSON.stringify(embedRes, null, 2));
}

test();
