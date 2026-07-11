import { GoogleGenAI } from '@google/genai';
export interface ExtractedArticle {
    url: string;
    publisherId: string;
    title: string;
    content: string;
    timestamp?: string;
    imageUrl?: string;
}

export interface ArticleCluster {
    id: string;
    themeHeadline: string;
    articles: ExtractedArticle[];
}

export interface SynthesizedArticle {
    title: string;
    summary: string;
    content: string; // Markdown
    sources: string[];
    imageUrl?: string;
    publishedAt: string;
}

export class SynthesisEngine {
    private ai: GoogleGenAI;

    constructor() {
        if (!process.env.GEMINI_API_KEY) {
            throw new Error('GEMINI_API_KEY is not set');
        }
        this.ai = new GoogleGenAI({ apiKey: process.env.GEMINI_API_KEY });
    }

    public async synthesize(cluster: ArticleCluster): Promise<SynthesizedArticle | null> {
        console.log(`[Synthesis] Synthesizing cluster: "${cluster.themeHeadline}" (${cluster.articles.length} sources)`);

        const prompt = `
You are the Chief Editor of "Red Letter", a radically objective, autonomous news organization.
Your goal is to synthesize the following raw articles from different publishers into a SINGLE, perfectly unbiased, highly readable news article.

RULES:
1. PURE OBJECTIVITY: Strip away all ideological spin, sensationalism, loaded adjectives, and editorializing present in the source articles.
2. UNIVERSAL FACTS: Cross-reference the articles. Only include facts that are widely agreed upon. If publishers disagree on a fact, explicitly state the disagreement neutrally (e.g., "Publisher X reported Y, while Publisher Z reported W").
3. TONE: Serious, authoritative, factual, and concise. Do not use buzzwords.
4. FORMATTING: Output the final article in beautifully formatted Markdown. Use paragraphs, bullet points if necessary, and clean structure. Do NOT wrap the entire response in markdown code blocks (\`\`\`markdown). Just output the raw markdown.
5. LENGTH: Aim for a comprehensive but concise synthesis (approx 400-800 words depending on complexity).

Respond ONLY with a JSON object in this exact format:
{
  "title": "A perfectly neutral, engaging headline",
  "summary": "A concise 2-sentence summary of the article",
  "content": "The full markdown content of the synthesized article"
}

RAW SOURCE ARTICLES (Truncated to avoid token limits):
${cluster.articles.map((a, i) => `--- SOURCE ${i+1} (${a.publisherId}) ---\nURL: ${a.url}\nTITLE: ${a.title}\nCONTENT: ${a.content.substring(0, 4000)}...\n`).join('\n')}
`;

        try {
            console.log(`[Synthesis] Synthesizing cluster: "${cluster.articles[0].title}" (${cluster.articles.length} sources)`);
            
            // Sleep for 4.5 seconds to respect the 15 RPM limit of gemini-3.1-flash-lite
            await new Promise(r => setTimeout(r, 4500));

            const response = await this.ai.models.generateContent({
                model: 'gemini-3.1-flash-lite',
                contents: prompt,
                config: {
                    responseMimeType: 'application/json',
                    temperature: 0.1, // Keep it highly objective and deterministic
                }
            });

            if (!response.text) {
                throw new Error("Empty response from LLM");
            }

            const text = response.text || '';
            const result = JSON.parse(text);

            if (result && result.title && result.content) {
                // Find a hero image from the sources
                const imageSource = cluster.articles.find(a => a.imageUrl && a.imageUrl.length > 5);
                
                return {
                    title: result.title,
                    summary: result.summary || "No summary provided.",
                    content: result.content,
                    sources: cluster.articles.map(a => a.url),
                    imageUrl: imageSource?.imageUrl,
                    publishedAt: new Date().toISOString()
                };
            }
        } catch (error: any) {
            console.error(`[Synthesis] Error synthesizing cluster:`, error.message || error);
        } return null;
    }
}
