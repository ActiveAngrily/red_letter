"use client";

import { useState, useTransition } from 'react';
import Link from 'next/link';
import Image from 'next/image';
import { signUpWithEmail } from '../actions';

export default function SignupPage() {
  const [error, setError] = useState<string | null>(null);
  const [isPending, startTransition] = useTransition();

  const handleSubmit = async (formData: FormData) => {
    setError(null);
    startTransition(async () => {
      const response = await signUpWithEmail(formData);
      if (response?.error) {
        setError(response.error);
      }
    });
  };

  return (
    <div className="min-h-screen flex bg-background">
      {/* Left Column - Form */}
      <div className="w-full lg:w-[45%] flex flex-col justify-center px-8 md:px-16 lg:px-24 xl:px-32 relative z-10 bg-background">
        <Link href="/" className="absolute top-8 left-8 md:top-12 md:left-16 font-sans font-bold text-sm tracking-widest uppercase hover:text-accent transition-colors flex items-center gap-2">
          <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M10 19l-7-7m0 0l7-7m-7 7h18" /></svg>
          Back to Reading
        </Link>
        
        <div className="w-full max-w-md mx-auto">
          <h1 className="font-headline font-black text-4xl md:text-5xl mb-3 tracking-tight text-foreground">
            Join the Truth.
          </h1>
          <p className="font-body text-gray-500 mb-10 text-lg">
            Create an account to manage your preferences and access our objective archives.
          </p>

          <form action={handleSubmit} className="space-y-6">
            {error && (
              <div className="bg-red-50 text-red-600 p-4 border border-red-200 text-sm font-sans">
                {error}
              </div>
            )}

            <div>
              <label className="block text-xs font-bold uppercase tracking-widest text-foreground mb-2">
                Full Name
              </label>
              <input
                type="text"
                name="name"
                className="w-full px-4 py-3 bg-transparent border border-border text-foreground focus:outline-none focus:border-foreground transition-colors font-sans"
                placeholder="Jane Doe"
                required
                disabled={isPending}
              />
            </div>

            <div>
              <label className="block text-xs font-bold uppercase tracking-widest text-foreground mb-2">
                Email Address
              </label>
              <input
                type="email"
                name="email"
                className="w-full px-4 py-3 bg-transparent border border-border text-foreground focus:outline-none focus:border-foreground transition-colors font-sans"
                placeholder="reader@theredletter.com"
                required
                disabled={isPending}
              />
            </div>
            
            <div>
              <label className="block text-xs font-bold uppercase tracking-widest text-foreground mb-2">
                Password
              </label>
              <input
                type="password"
                name="password"
                className="w-full px-4 py-3 bg-transparent border border-border text-foreground focus:outline-none focus:border-foreground transition-colors font-sans"
                placeholder="••••••••"
                required
                minLength={8}
                disabled={isPending}
              />
            </div>

            <button
              type="submit"
              disabled={isPending}
              className="w-full bg-accent text-white py-4 font-bold uppercase tracking-wider hover:opacity-90 transition-opacity mt-4 cursor-pointer disabled:opacity-50 flex justify-center items-center gap-2"
            >
              {isPending ? (
                <>
                  <svg className="animate-spin -ml-1 mr-2 h-4 w-4 text-white" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
                    <circle className="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="4"></circle>
                    <path className="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"></path>
                  </svg>
                  Creating account...
                </>
              ) : (
                "Create Account"
              )}
            </button>
          </form>

          <div className="mt-8 pt-8 border-t border-border">
            <p className="text-center font-sans text-sm text-gray-500">
              Already have an account?{' '}
              <Link href="/auth/login" className="font-bold text-foreground hover:text-accent transition-colors">
                Log in
              </Link>
            </p>
          </div>
        </div>
      </div>

      {/* Right Column - Image */}
      <div className="hidden lg:block lg:w-[55%] relative bg-[#111111]">
        <div className="absolute inset-0 bg-black/20 z-10" />
        <Image 
          src="https://images.unsplash.com/photo-1588681664899-f142ff2dc9b1?q=80&w=1974&auto=format&fit=crop" 
          alt="Vintage printing press and newspapers" 
          fill
          className="absolute inset-0 w-full h-full object-cover opacity-80"
          unoptimized
        />
        <div className="absolute bottom-12 left-12 right-12 z-20 text-white">
          <blockquote className="font-headline font-bold text-3xl md:text-4xl leading-tight mb-4">
            &quot;We must never confuse elegance with snobbery.&quot;
          </blockquote>
          <p className="font-sans font-bold uppercase tracking-widest text-accent text-sm">
            — Yves Saint Laurent
          </p>
        </div>
      </div>
    </div>
  );
}
