"use server";

import { createAdminClient, createSessionClient } from "@/lib/server/appwrite";
import { cookies } from "next/headers";
import { ID } from "node-appwrite";
import { redirect } from "next/navigation";

export async function signUpWithEmail(formData: FormData) {
  const name = formData.get("name") as string;
  const email = formData.get("email") as string;
  const password = formData.get("password") as string;

  if (!email || !password || !name) {
    return { error: "Name, email, and password are required" };
  }

  try {
    const { account } = await createAdminClient();
    
    // Create the user in Appwrite
    await account.create(ID.unique(), email, password, name);

    // Immediately log them in
    const session = await account.createEmailPasswordSession(email, password);
    
    const cookieStore = await cookies();
    cookieStore.set("session", session.secret, {
      path: "/",
      httpOnly: true,
      sameSite: "strict",
      secure: process.env.NODE_ENV === "production",
      expires: new Date(session.expire),
    });
    
  } catch (error: any) {
    console.error("Signup error:", error);
    return { error: error.message || "Failed to create account" };
  }
  
  redirect("/");
}

export async function loginWithEmail(formData: FormData) {
  const email = formData.get("email") as string;
  const password = formData.get("password") as string;

  if (!email || !password) {
    return { error: "Email and password are required" };
  }

  try {
    const { account } = await createAdminClient();
    
    // Appwrite creates the session
    const session = await account.createEmailPasswordSession(email, password);
    
    // Set cookie for Next.js
    const cookieStore = await cookies();
    cookieStore.set("session", session.secret, {
      path: "/",
      httpOnly: true,
      sameSite: "strict",
      secure: process.env.NODE_ENV === "production",
      expires: new Date(session.expire),
    });
    
  } catch (error: any) {
    console.error("Login error:", error);
    return { error: error.message || "Failed to log in" };
  }
  
  redirect("/");
}

export async function logout() {
  try {
    const { account } = await createSessionClient();
    
    // Delete session from Appwrite
    await account.deleteSession("current");
    
    // Delete local cookie
    const cookieStore = await cookies();
    cookieStore.delete("session");
  } catch (error) {
    console.error("Logout error:", error);
  }

  redirect("/auth/login");
}

export async function getLoggedInUser() {
  try {
    const { account } = await createSessionClient();
    return await account.get();
  } catch (error) {
    return null;
  }
}

export async function updateUserProfile(formData: FormData) {
  const name = formData.get("name") as string;
  
  if (!name || name.trim() === "") {
    return { error: "Name is required" };
  }

  try {
    const { account } = await createSessionClient();
    await account.updateName(name);
    return { success: true };
  } catch (error: any) {
    console.error("Update profile error:", error);
    return { error: error.message || "Failed to update profile" };
  }
}
