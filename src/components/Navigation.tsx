"use client";

import { useState, useEffect } from 'react';
import Link from 'next/link';
import Image from 'next/image';
import { useTheme } from 'next-themes';
import { logout } from '@/app/auth/actions';
import { Models } from 'node-appwrite';

const defaultSections = [
  { name: 'India', id: 'india' },
  { name: 'World', id: 'world' },
  { name: 'Politics', id: 'politics' },
  { name: 'Business', id: 'business' },
  { name: 'Tech', id: 'tech' },
  { name: 'Sports', id: 'sports' },
  { name: 'Culture', id: 'culture' },
];

interface NavigationProps {
  initialUser: Models.User<Models.Preferences> | null;
}

export default function Navigation({ initialUser }: NavigationProps) {
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const [isScrolled, setIsScrolled] = useState(false);
  const { theme, setTheme, systemTheme } = useTheme();
  const [mounted, setMounted] = useState(false);
  
  const user = initialUser;

  useEffect(() => {
    const timer = setTimeout(() => setMounted(true), 0);
    const handleScroll = () => {
      setIsScrolled(window.scrollY > 50);
    };
    window.addEventListener('scroll', handleScroll);
    return () => {
      clearTimeout(timer);
      window.removeEventListener('scroll', handleScroll);
    };
  }, []);

  const getUserInitials = () => {
    if (!user || !user.name) return 'U';
    return user.name.charAt(0).toUpperCase();
  };

  const currentTheme = theme === 'system' ? systemTheme : theme;
  const toggleTheme = () => {
    setTheme(currentTheme === 'dark' ? 'light' : 'dark');
  };

  const renderThemeToggle = (className = "") => {
    if (!mounted) return <div className={`w-6 h-6 ${className}`}></div>;
    return (
      <button 
        onClick={toggleTheme}
        className={`text-foreground hover:text-accent transition-colors flex items-center justify-center cursor-pointer ${className}`}
        aria-label="Toggle Theme"
      >
        {currentTheme === 'dark' ? (
          <svg className="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 3v1m0 16v1m9-9h-1M4 12H3m15.364 6.364l-.707-.707M6.343 6.343l-.707-.707m12.728 0l-.707.707M6.343 17.657l-.707.707M16 12a4 4 0 11-8 0 4 4 0 018 0z" /></svg>
        ) : (
          <svg className="w-5 h-5" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M20.354 15.354A9 9 0 018.646 3.646 9.003 9.003 0 0012 21a9.003 9.003 0 008.354-5.646z" /></svg>
        )}
      </button>
    );
  };

  return (
    <>
      <div className="h-[140px] md:h-[174px] w-full shrink-0" />
      <header className={`w-full flex flex-col bg-background z-40 fixed top-0 transition-all duration-700 ease-in-out ${isScrolled ? 'shadow-sm border-b border-border' : ''}`}>
        {/* Tier 1: Utility & Brand */}
        <div className={`flex items-center justify-between px-4 md:px-8 max-w-[1400px] mx-auto w-full transition-all duration-700 ease-in-out ${isScrolled ? 'py-1 md:py-2' : 'py-3'}`}>
          <div className="flex items-center space-x-4 flex-1">
            <button 
              onClick={() => setIsMenuOpen(true)}
              className="text-foreground hover:text-accent transition-colors"
              aria-label="Open Menu"
            >
              <svg className="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 6h16M4 12h16M4 18h16" /></svg>
            </button>

          </div>
          
          <div className="flex justify-center flex-shrink-0">
            <Link href="/" className="flex justify-center items-center">
              <div className={`flex items-center justify-center transition-all duration-700 ease-in-out ${isScrolled ? 'w-36 h-12 md:w-48 md:h-16' : 'w-48 h-16 md:w-72 md:h-24'}`}>
                <div className={`relative shrink-0 w-48 h-16 md:w-72 md:h-24 transition-transform duration-700 ease-in-out origin-center ${isScrolled ? 'scale-[0.75] md:scale-[0.666]' : 'scale-100'}`}>
                  <Image 
                    src="/logo_redletter/logofull-light.svg" 
                    alt="The Daily" 
                    fill
                    className="dark:hidden object-contain object-center"
                    priority
                  />
                  <Image 
                    src="/logo_redletter/logofull-dark.svg" 
                    alt="The Daily" 
                    fill
                    className="hidden dark:block object-contain object-center"
                    priority
                  />
                </div>
              </div>
            </Link>
          </div>

          <div className="flex items-center space-x-4 flex-1 justify-end">
            {!user ? (
              <Link href="/auth/login" className="text-sm font-bold tracking-wider uppercase text-foreground hover:text-accent transition-colors">
                Log In
              </Link>
            ) : (
              <div className="relative group pt-4 pb-4">
                <button className="flex items-center justify-center w-9 h-9 rounded-full bg-foreground text-background font-bold text-sm hover:bg-accent hover:text-white transition-colors focus:outline-none shadow-sm cursor-pointer">
                  {getUserInitials()}
                </button>
                {/* Dropdown Menu */}
                <div className="absolute right-0 top-full mt-0 w-56 bg-background border border-border shadow-xl opacity-0 invisible group-hover:opacity-100 group-hover:visible transition-all duration-200 ease-in-out z-50">
                  <div className="p-4 border-b border-border bg-gray-50 dark:bg-gray-900">
                    <p className="text-sm font-bold text-foreground truncate font-sans">{user.name}</p>
                    <p className="text-xs text-gray-500 truncate mt-1">{user.email}</p>
                  </div>
                  <div className="py-2 font-sans font-medium text-sm">
                    <Link href="/profile" className="block px-4 py-2 text-foreground hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors">
                      Profile & Settings
                    </Link>
                    <form action={logout}>
                      <button 
                        type="submit"
                        className="block w-full text-left px-4 py-2 text-red-600 hover:bg-red-50 dark:hover:bg-red-900/30 transition-colors cursor-pointer"
                      >
                        Log Out
                      </button>
                    </form>
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Tier 2: Categories */}
        <div className={`w-full transition-all duration-700 ease-in-out overflow-hidden border-b border-border ${isScrolled ? 'max-h-0 opacity-0 border-transparent' : 'max-h-24 opacity-100'}`}>
          <nav className="w-full border-t border-border py-2 overflow-x-auto">
            <ul className="flex items-center justify-center space-x-6 md:space-x-8 px-4 max-w-[1400px] mx-auto min-w-max text-xs md:text-sm font-bold uppercase tracking-widest">
              {defaultSections.map((sec) => (
                <li key={sec.id}>
                  <Link href={`/?category=${sec.id}`} className="text-foreground hover:text-accent transition-colors whitespace-nowrap">
                    {sec.name}
                  </Link>
                </li>
              ))}
            </ul>
          </nav>
        </div>
      </header>

      {/* Slide-out Menu Overlay */}
      {/* Backdrop */}
      <div 
        className={`fixed inset-0 bg-black/50 z-50 transition-opacity duration-300 ${isMenuOpen ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'}`}
        onClick={() => setIsMenuOpen(false)}
      />
      
      {/* Drawer */}
      <div 
        className={`fixed top-0 left-0 h-full w-80 bg-background z-50 transform transition-transform duration-300 ease-in-out border-r border-border shadow-2xl ${isMenuOpen ? 'translate-x-0' : '-translate-x-full'}`}
      >
        <div className="flex flex-col h-full">
          <div className="flex items-center justify-between p-6 border-b border-border">
            <span className="font-headline font-bold text-xl tracking-wider uppercase">Menu</span>
            <button 
              onClick={() => setIsMenuOpen(false)}
              className="text-foreground hover:text-accent transition-colors"
              aria-label="Close Menu"
            >
              <svg className="w-6 h-6" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" /></svg>
            </button>
          </div>
          <div className="p-6 overflow-y-auto flex-1">
            <div className="flex items-center justify-between mb-8 pb-4 border-b border-border">
              <span className="font-sans text-sm font-bold uppercase tracking-wider text-gray-500">Theme</span>
              {renderThemeToggle("w-8 h-8 bg-gray-100 dark:bg-[#161616] rounded-full")}
            </div>

            <ul className="flex flex-col space-y-4">
              {defaultSections.map((sec) => (
                <li key={sec.id}>
                  <Link 
                    href={`/?category=${sec.id}`} 
                    className="text-lg font-bold uppercase tracking-wider text-foreground hover:text-accent transition-colors block"
                    onClick={() => setIsMenuOpen(false)}
                  >
                    {sec.name}
                  </Link>
                </li>
              ))}
            </ul>
            <div className="mt-8 pt-8 border-t border-border flex flex-col space-y-4">

              
              {!user ? (
                <>
                  <Link href="/auth/login" className="w-full text-left text-lg font-bold uppercase tracking-wider text-foreground hover:text-accent transition-colors" onClick={() => setIsMenuOpen(false)}>
                    Log In
                  </Link>
                </>
              ) : (
                <>
                  <Link href="/profile" className="w-full text-left text-lg font-bold uppercase tracking-wider text-foreground hover:text-accent transition-colors" onClick={() => setIsMenuOpen(false)}>
                    Profile
                  </Link>
                  <form action={logout}>
                    <button 
                      type="submit"
                      onClick={() => setIsMenuOpen(false)}
                      className="w-full text-left text-lg font-bold uppercase tracking-wider text-red-600 hover:text-red-500 transition-colors cursor-pointer"
                    >
                      Log Out
                    </button>
                  </form>
                </>
              )}
            </div>
          </div>
        </div>
      </div>
    </>
  );
}
