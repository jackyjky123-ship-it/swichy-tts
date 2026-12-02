import React from "react";

interface LiveRegionProps {
  politeMessage: string;
  assertiveMessage: string;
}

export const LiveRegion: React.FC<LiveRegionProps> = ({
  politeMessage,
  assertiveMessage,
}) => {
  return (
    <>
      <div aria-live="polite" aria-atomic="true" className="sr-only">
        {politeMessage}
      </div>
      <div aria-live="assertive" aria-atomic="true" className="sr-only">
        {assertiveMessage}
      </div>
    </>
  );
};
