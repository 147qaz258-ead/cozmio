CREATE TYPE "public"."agent_connection_status" AS ENUM('online', 'offline', 'manual', 'unknown');--> statement-breakpoint
CREATE TYPE "public"."agent_endpoint_kind" AS ENUM('internal', 'manual', 'openrouter', 'a2a', 'external_url');--> statement-breakpoint
CREATE TYPE "public"."agent_match_provider_status" AS ENUM('not_run', 'provider_success', 'provider_error', 'local_fallback');--> statement-breakpoint
CREATE TYPE "public"."agent_match_run_status" AS ENUM('preview', 'completed', 'claimed', 'failed', 'expired');--> statement-breakpoint
CREATE TYPE "public"."agent_profile_status" AS ENUM('draft', 'active', 'hidden', 'disabled');--> statement-breakpoint
CREATE TYPE "public"."ai_provider_run_status" AS ENUM('success', 'error', 'fallback');--> statement-breakpoint
CREATE TYPE "public"."publish_status" AS ENUM('draft', 'published');--> statement-breakpoint
ALTER TYPE "public"."token_type" ADD VALUE 'session';--> statement-breakpoint
CREATE TABLE "agent_match_candidates" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"match_run_id" uuid NOT NULL,
	"agent_profile_id" uuid,
	"rank" integer NOT NULL,
	"score" integer NOT NULL,
	"confidence" text DEFAULT 'medium' NOT NULL,
	"reasons" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"limits" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"next_action" text DEFAULT 'create_task' NOT NULL,
	"profile_snapshot" jsonb NOT NULL,
	"created_at" timestamp DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "agent_match_runs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"user_id" uuid,
	"anonymous_claim_token_hash" text,
	"request_text" text NOT NULL,
	"source" text DEFAULT 'unknown' NOT NULL,
	"status" "agent_match_run_status" DEFAULT 'preview' NOT NULL,
	"provider_status" "agent_match_provider_status" DEFAULT 'not_run' NOT NULL,
	"local_fallback" boolean DEFAULT false NOT NULL,
	"provider" text,
	"model" text,
	"preview_payload_json" jsonb,
	"full_payload_json" jsonb,
	"claimed_at" timestamp,
	"expires_at" timestamp,
	"created_at" timestamp DEFAULT now() NOT NULL,
	"updated_at" timestamp DEFAULT now() NOT NULL,
	CONSTRAINT "agent_match_runs_anonymous_claim_token_hash_unique" UNIQUE("anonymous_claim_token_hash")
);
--> statement-breakpoint
CREATE TABLE "agent_profiles" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"slug" text NOT NULL,
	"name" text NOT NULL,
	"summary" text NOT NULL,
	"category" text DEFAULT 'general' NOT NULL,
	"tags" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"capabilities" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"limitations" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"example_tasks" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"status" "agent_profile_status" DEFAULT 'active' NOT NULL,
	"connection_status" "agent_connection_status" DEFAULT 'unknown' NOT NULL,
	"endpoint_kind" "agent_endpoint_kind" DEFAULT 'manual' NOT NULL,
	"endpoint_url" text,
	"a2a_card_json" jsonb,
	"source" text DEFAULT 'starter' NOT NULL,
	"created_at" timestamp DEFAULT now() NOT NULL,
	"updated_at" timestamp DEFAULT now() NOT NULL,
	CONSTRAINT "agent_profiles_slug_unique" UNIQUE("slug")
);
--> statement-breakpoint
CREATE TABLE "ai_provider_runs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"match_run_id" uuid,
	"provider" text NOT NULL,
	"model" text NOT NULL,
	"status" "ai_provider_run_status" NOT NULL,
	"latency_ms" integer,
	"input_hash" text NOT NULL,
	"raw_output" text,
	"parsed_output_json" jsonb,
	"error_message" text,
	"audit_metadata" jsonb,
	"created_at" timestamp DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "articles" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"vol_id" uuid NOT NULL,
	"order" text DEFAULT '0' NOT NULL,
	"title" text NOT NULL,
	"slug" text NOT NULL,
	"content" text NOT NULL,
	"video_url" text,
	"created_at" timestamp DEFAULT now() NOT NULL,
	"updated_at" timestamp DEFAULT now() NOT NULL,
	CONSTRAINT "articles_slug_unique" UNIQUE("slug")
);
--> statement-breakpoint
CREATE TABLE "posts" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"slug" text NOT NULL,
	"title" text NOT NULL,
	"summary" text,
	"content" text NOT NULL,
	"cover_image" text,
	"category" text DEFAULT 'general' NOT NULL,
	"tags" jsonb DEFAULT '[]'::jsonb,
	"status" "publish_status" DEFAULT 'draft' NOT NULL,
	"published_at" timestamp,
	"created_at" timestamp DEFAULT now() NOT NULL,
	"updated_at" timestamp DEFAULT now() NOT NULL,
	CONSTRAINT "posts_slug_unique" UNIQUE("slug")
);
--> statement-breakpoint
CREATE TABLE "volumes" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"vol_number" text NOT NULL,
	"title" text NOT NULL,
	"description" text,
	"cover_image" text,
	"status" "publish_status" DEFAULT 'draft' NOT NULL,
	"created_at" timestamp DEFAULT now() NOT NULL,
	"updated_at" timestamp DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "agent_match_candidates" ADD CONSTRAINT "agent_match_candidates_match_run_id_agent_match_runs_id_fk" FOREIGN KEY ("match_run_id") REFERENCES "public"."agent_match_runs"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_match_candidates" ADD CONSTRAINT "agent_match_candidates_agent_profile_id_agent_profiles_id_fk" FOREIGN KEY ("agent_profile_id") REFERENCES "public"."agent_profiles"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agent_match_runs" ADD CONSTRAINT "agent_match_runs_user_id_users_id_fk" FOREIGN KEY ("user_id") REFERENCES "public"."users"("id") ON DELETE set null ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "ai_provider_runs" ADD CONSTRAINT "ai_provider_runs_match_run_id_agent_match_runs_id_fk" FOREIGN KEY ("match_run_id") REFERENCES "public"."agent_match_runs"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "articles" ADD CONSTRAINT "articles_vol_id_volumes_id_fk" FOREIGN KEY ("vol_id") REFERENCES "public"."volumes"("id") ON DELETE cascade ON UPDATE no action;