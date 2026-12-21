import { Button } from "../../components/ui";
import { redactSecrets } from "../../lib/redact";
import { type ChatViewProps } from "./chat";
import { ChatHeader } from "./components/ChatHeader";
import { Composer } from "./components/Composer";
import { ImageLightbox } from "./components/ImageLightbox";
import { MessageStream } from "./components/MessageStream";
import { useChat } from "./hooks/useChat";

export function ChatView(props: ChatViewProps) {
  const model = useChat(props);
  const { setError, error } = model;

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      <ChatHeader model={model} {...props} />

      {/* Error Banner */}
      {error && (
        <div className="flex items-start justify-between gap-3 border-b border-danger/30 bg-danger-bg px-6 py-2 text-xs text-danger">
          <span className="min-w-0 break-words">{redactSecrets(error)}</span>
          <Button
            onClick={() => setError(null)}
            variant="dismiss"
         >
            Dismiss
          </Button>
        </div>
      )}

      {/* Centered Message Stream */}
      <MessageStream model={model} runtimeOnline={props.runtimeOnline} />

      {/* Composer */}
      <Composer model={model} />

      {/* Lightbox Modal */}
      <ImageLightbox model={model} />
    </div>
  );
}
