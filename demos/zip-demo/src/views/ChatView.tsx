import { ChatPanel } from '../components/ChatPanel';
import { ArtifactsPanel } from '../components/ArtifactsPanel';

export function ChatView() {
  return (
    <div className="flex-1 flex overflow-hidden">
      <ChatPanel />
      <ArtifactsPanel />
    </div>
  );
}
