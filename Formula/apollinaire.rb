class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.12.3"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.3/apollinaire-v0.12.3-aarch64-apple-darwin.tar.gz"
      sha256 "979a89764c79879e43de85a82207b8d98845eb64160f6c45af88760055575f27"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.3/apollinaire-v0.12.3-x86_64-apple-darwin.tar.gz"
      sha256 "29ca4951339cef4053f2f407f97baefdd1c2126e91cd369bcedf77e2dfaaf607"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.3/apollinaire-v0.12.3-aarch64-unknown-linux-musl.tar.gz"
      sha256 "b12c02b5ec933b7816c0e27f9cd60cf75b7a176c969b193f668f13d6ee927082"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.12.3/apollinaire-v0.12.3-x86_64-unknown-linux-musl.tar.gz"
      sha256 "68f7c03fbcfd60b7937c3b39c37361a758ad45d836710faf2a67480648a7ad05"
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
