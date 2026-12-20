class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.9.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.9.0/apollinaire-v0.9.0-aarch64-apple-darwin.tar.gz"
      sha256 "0a881caae7f0e02238b9a5deb14b90b41903aee0ab150697ab63e8520f5d6146"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.9.0/apollinaire-v0.9.0-x86_64-apple-darwin.tar.gz"
      sha256 "ca66e81b1854ade6ba3a57d79cafece017a6b6b3038956c42758da7ee0d69aed"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.9.0/apollinaire-v0.9.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "8c8176a47003e329adc3650185d37ffa7b179e743a72858f389c576d4edba227"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.9.0/apollinaire-v0.9.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "936668ea1be2dd2c531e2259a35a99c93f70b113d7528f328ab000c4420eae34"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
