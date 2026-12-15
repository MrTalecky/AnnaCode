import { HugeiconsIcon, type IconSvgElement } from '@hugeicons/react';
import {
  DiscordIcon, DropboxIcon, FigmaIcon, GithubIcon, GitlabIcon, GoogleDriveIcon, InstagramIcon,
  MicrosoftTeamsIcon, NotionIcon, SlackIcon, TelegramIcon, TrelloIcon, YoutubeIcon,
} from '@hugeicons/core-free-icons';
import { BookOpen, Cable, CalendarDays, Database, Globe, Mail, MessageSquare, Palette, Server, Ticket } from 'lucide-react';

const brands: Record<string, IconSvgElement> = {
  discord: DiscordIcon, dropbox: DropboxIcon, figma: FigmaIcon, github: GithubIcon,
  gitlab: GitlabIcon, googledrive: GoogleDriveIcon, gdrive: GoogleDriveIcon, instagram: InstagramIcon,
  microsoftteams: MicrosoftTeamsIcon, notion: NotionIcon, slack: SlackIcon, telegram: TelegramIcon,
  trello: TrelloIcon, youtube: YoutubeIcon,
};

export function ConnectorGlyph({ label, size = 20, local }: { label: string; size?: number; local?: boolean }) {
  const tokens = label.toLowerCase().replace(/(google|microsoft)[ _-]+(drive|teams)/g, '$1$2').split(/[^a-z0-9]+/);
  const key = tokens.find(token => Object.hasOwn(brands, token));
  if (key) return <HugeiconsIcon icon={brands[key]} size={size} strokeWidth={1.75} aria-hidden="true" data-brand={key}/>;
  const Icon = connectorIcon(label, local);
  return <Icon size={size} aria-hidden="true"/>;
}

function connectorIcon(label: string, local?: boolean) {
  if (/youtrack|jira|linear/i.test(label)) return Ticket;
  if (/mail/i.test(label)) return Mail;
  if (/calendar/i.test(label)) return CalendarDays;
  if (/design|figma|canva/i.test(label)) return Palette;
  if (/sql|database|supabase/i.test(label)) return Database;
  if (/slack|chat|telegram/i.test(label)) return MessageSquare;
  if (/web|browser|search/i.test(label)) return Globe;
  if (/doc|notion|memory/i.test(label)) return BookOpen;
  return local ? Server : Cable;
}
