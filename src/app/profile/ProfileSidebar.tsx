"use client";

import { useState, useTransition } from "react";
import { updateUserProfile } from "../auth/actions";
import { useRouter } from "next/navigation";

interface ProfileSidebarProps {
  user: {
    name: string;
    email: string;
    memberSince: string;
  };
}

export function ProfileSidebar({ user }: ProfileSidebarProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isPending, startTransition] = useTransition();
  const router = useRouter();

  const handleUpdate = async (formData: FormData) => {
    setError(null);
    startTransition(async () => {
      const response = await updateUserProfile(formData);
      if (response?.error) {
        setError(response.error);
      } else {
        setIsEditing(false);
        router.refresh();
      }
    });
  };

  return (
    <div className="bg-background border border-border p-6 shadow-sm">
      <h2 className="text-xs font-bold uppercase tracking-widest text-gray-500 mb-6 border-b border-border pb-2">
        Account
      </h2>
      <div className="flex items-center space-x-4 mb-6">
        <div className="w-16 h-16 rounded-full bg-foreground text-background flex items-center justify-center font-headline font-bold text-2xl shrink-0">
          {user.name ? user.name.charAt(0).toUpperCase() : "?"}
        </div>
        <div className="min-w-0 flex-1">
          {isEditing ? (
            <form action={handleUpdate} className="space-y-2">
              <input
                type="text"
                name="name"
                defaultValue={user.name}
                className="w-full px-2 py-1 bg-transparent border border-border text-foreground focus:outline-none focus:border-foreground transition-colors font-sans text-sm"
                required
                disabled={isPending}
                autoFocus
              />
              {error && <p className="text-red-500 text-xs">{error}</p>}
              <div className="flex space-x-2">
                <button
                  type="submit"
                  disabled={isPending}
                  className="bg-foreground text-background px-3 py-1 text-xs font-bold uppercase tracking-wider hover:opacity-90 transition-opacity disabled:opacity-50"
                >
                  {isPending ? "Saving..." : "Save"}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setIsEditing(false);
                    setError(null);
                  }}
                  disabled={isPending}
                  className="border border-border text-foreground px-3 py-1 text-xs font-bold uppercase tracking-wider hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors"
                >
                  Cancel
                </button>
              </div>
            </form>
          ) : (
            <>
              <h3 className="font-bold text-foreground font-sans truncate" title={user.name}>{user.name}</h3>
              <p className="text-sm text-gray-500 truncate" title={user.email}>{user.email}</p>
            </>
          )}
        </div>
      </div>
      <p className="text-sm font-sans text-gray-500 mb-6">
        Reader since {user.memberSince}
      </p>
      {!isEditing && (
        <button
          onClick={() => setIsEditing(true)}
          className="w-full bg-transparent border border-border text-foreground py-2 text-sm font-bold uppercase tracking-wider hover:bg-gray-100 dark:hover:bg-gray-800 transition-colors cursor-pointer"
        >
          Edit Profile
        </button>
      )}
    </div>
  );
}
