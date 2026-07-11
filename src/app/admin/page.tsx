'use client';

import { useState } from 'react';

export default function AdminPage() {
    const [status, setStatus] = useState<string | null>(null);
    const [isLoading, setIsLoading] = useState(false);

    const handleTriggerWorker = async () => {
        setIsLoading(true);
        setStatus('Triggering worker...');
        try {
            const response = await fetch('/api/trigger-worker', {
                method: 'POST',
            });
            const data = await response.json();
            
            if (response.ok) {
                setStatus(`Success: ${data.message}`);
            } else {
                setStatus(`Error: ${data.error || 'Unknown error'}`);
            }
        } catch (error: any) {
            setStatus(`Failed to fetch: ${error.message}`);
        } finally {
            setIsLoading(false);
        }
    };

    return (
        <div className="container mx-auto p-8 max-w-2xl mt-12">
            <h1 className="text-3xl font-bold mb-6">Commander Admin</h1>
            
            <div className="bg-white dark:bg-zinc-900 shadow-md rounded-lg p-6 border border-zinc-200 dark:border-zinc-800">
                <h2 className="text-xl font-semibold mb-4">News Aggregator Engine</h2>
                <p className="text-zinc-600 dark:text-zinc-400 mb-6">
                    Manually trigger the GitHub Actions worker to scrape, cluster, and synthesize news.
                    This will send a repository dispatch event to the worker project.
                </p>
                
                <button 
                    onClick={handleTriggerWorker}
                    disabled={isLoading}
                    className="bg-blue-600 hover:bg-blue-700 text-white font-medium py-2 px-6 rounded-md disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
                >
                    {isLoading ? 'Triggering...' : 'Trigger Worker'}
                </button>

                {status && (
                    <div className={`mt-4 p-4 rounded-md ${status.startsWith('Error') || status.startsWith('Failed') ? 'bg-red-50 text-red-700 dark:bg-red-900/20 dark:text-red-400' : 'bg-green-50 text-green-700 dark:bg-green-900/20 dark:text-green-400'}`}>
                        {status}
                    </div>
                )}
            </div>
        </div>
    );
}
